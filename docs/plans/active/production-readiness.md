# Production readiness

Status: active
Owner: agent
Date: 2026-12-13

Keep use experimental. The local results support further trials.
We lack evidence for deployment on critical projects.

## Goal

Make the harness dependable for large teams on critical projects.
Help Codex and Claude Code reach a verified repair with less waiting, reading and owner intervention.

| Priority | What to improve | What would rule out a change |
| --- | --- | --- |
| 1. Accuracy | Detect planted faults. Match each report to its inputs, run and verdict. | A missed fault, a false pass, weaker enforcement or lost evidence. |
| 2. Speed | Reduce edit-to-repair time, including failed attempts. Measure CI wait and worker time separately. | Faster output hides slower repairs, extra retries or work moved to another job. |
| 3. Usefulness | Give the reader the next action and its source. Count all reads, wrong edits and needless questions. | A shorter answer loses a rule, correction, exception or owner decision. |

Run the [next experiments](2026-12-15-feedback.md) in short cycles. Start with the largest unresolved cost
or risk. Predict a result, plant a failure and compare with the current version on the same inputs.
Keep a change only after a repeat and independent review. Record negative results and choose the
next test that can change the decision.

For each supported environment, report what passed, what failed and what remains unknown.
Require repeatable evidence for concurrent edits, recovery, upgrades and CI enforcement at team scale.
Keep critical use experimental until the agreed criteria hold and an independent team confirms the
result in real work. Use public examples here. Keep adopter data in the adopting project.

Keep the [six agreed goals and decision rules](../../research/measurement/2026-12-10-good-version-plan.md).
Record the tested revision, environment, case count and missing evidence for each decision.
A skipped, deferred or unmeasured check cannot establish a pass.

| Goal | Evidence so far | What is missing |
| --- | --- | --- |
| Installation | The [first trial](../done/2026-12-12-short-setup.md) used local caches. The [repeat](#can-a-project-reach-a-useful-check-in-five-minutes) included the clone and build. All six totals were under five minutes. | Repeat with other operating systems and a real adopter. |
| CI | [Local setup and upgrade trials](../done/2026-12-12-pack-integration.md) cover generated files. The [push trial](#did-the-required-status-rule-pass-when-the-pull-request-merged) found three bypasses. | Observe the first pull request of a new adopter on GitHub. Verify the required job and independent enforcement of protected changes. |
| Autonomy | [Four local retries](../done/2026-12-12-fast-cycle.md) needed no owner question. | The [adoption trial](#did-ci-check-the-change-before-merge) lacks a complete count of needless questions and ordinary approvals. |
| Reports | Both repeat reports cited the gate. The [delivery trial](#which-run-describes-the-commit) exposed an ambiguous pass count. | Two [adopter reports](#did-ci-check-the-change-before-merge) had stale CI claims. Repeat with saved records and step results. |
| Review | Both prompts met the targets in the [historical trial](../../research/measurement/results/2026-12-13-historical-review.md) on excerpts. Both flagged the same valid case. | Test complete pull requests with a separate team. Verify the caller and the cited lines. |
| Size and value | The [shared Python trial](../../research/measurement/results/2026-12-13-shared-python.md) favored the short map on cost. See the [current core count](2026-12-13-dream.md#can-a-new-correction-invalidate-a-saved-list). | The core exceeds the limit. Test deeper dependencies and retain rule meaning and local links. |

Use the [settings report](#can-a-successful-job-establish-the-review-settings) before a real trial. [R-88](../../rulings.md) records an earlier gap in workflow review.
A local check cannot establish what the forge enforces.
Keep the [owner queue](../../owner-queue.md) separate from routine experiments.

## Paths

The [Rust list trial](#can-an-incomplete-list-hide-a-test) covers the test integrity check,
its list reader and tests, `runner/tests/ci_base.rs`, [T-06](../../../THREATS.md#t-06), the design, rulings and this plan.

The [cleanup trial](#what-remains-after-the-integration-tests) covers eight suites under
`runner/tests/`, their shared `support/mod.rs`, the rulings and this plan.

The [staged trial](#can-an-unstaged-edit-hide-a-staged-failure) covers `runner/src/git{.rs,/staged.rs}`,
`runner/src/commands/verify{.rs,/ledger_rows.rs}`, `runner/tests/first_run.rs` and `tools/probe_gate_reports.py`.
Update the delivery skill, harness standard, pack guide, threats, rulings and this plan.

The local input trial covers verify planning, its tests, the pack guide, rulings and this plan.
Delete a configured input before the first branch commit. Check staged and unstaged results,
a root commit, the default tip in CI and a checkout without a trusted default.

The [native cache trial](#can-a-cache-hit-change-a-native-object) covers the probe, its tests,
the tools threat model, CI tools guide, rulings and this plan.
After a compile error, require a hit on a fresh server and compare the repair with its original control.
Compare C++ builds through Cargo on an isolated worker. Keep caches optional.

The Linux release plan covers the offline planner and its tests, the Linux install trial,
the trial workflow, the CI tools guide, the tools threat model, rulings and this plan.
Check a private adopter configuration in a disposable copy. Keep the runner pin, user setup and all gates.
Test both CPU choices, wrong pins, setup conflicts, repeat runs and failed installs.

The [branch build trial](#can-tests-reuse-the-branch-build) covers this repository's CI install command, the branch installer, dogfood tests,
both generated workflows, the threat model, design, rulings and this plan.
Check the installed profile, private paths, a failed build and the complete test list before rollout.
Keep the base runner separate. Sync the workflows after the trusted command lands.

The [CI environment trial](#can-a-fresh-worker-write-less-test-data) covers program settings, gate loading,
pack rendering, verification, test fixtures, this repository's gates, the threat model, design, rulings,
pack guide, harness standard and this plan.

The [Cargo worker trial](#can-cargo-workers-share-more-builds) covers `tools/probe_cargo_workers.py`,
its tests, the tools threat model, CI tools guide, rulings and this plan.

The [lockfile trial](#can-a-failed-git-query-start-an-unlocked-build) covers verification, base lockfiles,
unit arguments, the Git tree query, verification and CI tests, harness standard, threat model, design, rulings and this plan.

The [timing trial](#which-steps-take-the-most-time-in-ci) covers the verification command, CI dispatcher,
step times, verification and CI tests, checkout reader and tests, harness standard, both threat models, rulings and this plan.

The [linked worktree trial](#can-verification-reuse-the-main-checkout) covers verification, workspace runs,
check state, both test inventories, the ledger, CI tests, the root threat model, rulings and this plan.

The [delay trial](#can-a-slow-index-query-outlast-a-test-list) covers Git, tool selection, list discovery,
CI tests, the root threat model, design, rulings and this plan.

The [index trial](#how-many-index-entries-does-a-project-tool-need) covers Git queries, project tools,
Git and CI tests, the root threat model, design, rulings and this plan.

The [path lookup trial](#how-often-do-test-lists-need-the-git-directory) covers language lists,
Git tests, the root threat model, design, rulings and this plan.

The [partial list trial](#can-one-unit-hide-a-missing-test-list) covers language lists, check output,
check state, verification, the row renderer, CI tests, the gate reader and its tests,
both threat models, harness standard, design, rulings and this plan.

The [panic location trial](#can-a-panic-path-contain-an-xml-tag) covers the nextest parser and its tests,
the root threat model, design, rulings and this plan.

The [nextest count trial](#can-a-summary-hide-a-missing-test-result) covers the nextest parser,
the parser registry, the command test, the root threat model, design, rulings and this plan.

The [generated test trial](#can-nextest-find-tests-when-the-source-count-is-zero) covers Rust test integrity,
its listing reader, unit and CI tests, the root threat model, harness standard, design, rulings and this plan.

The [inventory overlap trial](#can-one-test-list-delete-another) covers the check registry, inventory checkout,
Rust and language listings, Git reservation, base runner, test integrity and CI tests,
the root threat model, harness standard, design, rulings and this plan.

The [concurrent build trial](#can-two-builds-use-the-same-temporary-folder) covers `runner/src/commands/verify/base_run.rs`,
`runner/src/git.rs`, `runner/tests/ci_base.rs`, the root threat model, harness standard, design, rulings and this plan.

The [base build trial](#can-a-base-build-stall-both-passes) covers `runner/src/commands/verify/base_run.rs`,
`runner/tests/ci_base.rs`, the root threat model, harness standard, design, rulings and this plan.

The [retry trial](#can-one-report-hide-a-failed-attempt) covers the generic and nextest parsers,
their tests, the root threat model, design, rulings and this plan.

The [JUnit trial](#can-the-runner-assign-junit-paths) covers gate settings, verification, argument expansion,
the generic parser, their tests, `no_vcs`, the interruption and gate report probes, the root threat model,
the harness standard, pack guide, design, rulings and this plan.

The [registry trial](#can-an-open-pipe-hide-a-read-error) covers `runner/src/verify/run_step/listing.rs`,
`runner/tests/install_tier.rs`, the root threat model, rulings and this plan.

The owner requested binary distribution, CI and cache work on 2026-12-15.
The [bundle trial](#can-jobs-share-a-runner-download) also covers `.github/workflows/runner-bundles.yml`,
`tools/runner_bundle.py`, its tests, `runner/ci-branch.py` and `runner/tests/dogfood.rs`.
Keep release publication, credentials and forge settings with the owner.

The [runner archive trial](#can-ci-restore-a-compressed-runner) covers the CI settings and generator,
`tools/ci_runner.py`, its tests, `tools/ci_releases.py`, the Linux install workflow, both threat models,
the design, CI tools guide, rulings and this plan.

The [Rust cache trial](#can-separate-jobs-use-the-same-build-path) covers `runner/src/sync/ci.rs`,
both threat models, the CI tools guide, rulings and this plan.

The [review event trial](#can-a-review-comment-replace-required-checks) covers `runner/src/sync/ci.rs`,
`.github/workflows/ci.yml`, the root threat model, harness standard, adoption guide, rulings and this plan.

The [child wait trial](#can-short-commands-finish-sooner) covers `runner/src/child.rs`, the root threat model, rulings and this plan.

The [hosted trial](#can-a-successful-install-hide-a-release-miss) covers `.github/workflows/linux-install.yml`,
`tools/probe_linux_install.sh`, the tool threat model, CI tools guide, rulings and this plan.

The [archive trial](#can-a-worker-reuse-linux-tool-archives) covers `tools/ci_releases.py`, its tests,
the Linux probe, the tool threat model, CI tools guide, rulings and this plan.

The [runner setup trial](#can-jobs-share-a-cargo-folder) covers `runner/ci-install.sh`,
`runner/src/sync/ci.rs`, `tools/THREATS.md`, the CI guide, design, rulings and this plan.

The [installer trial](#can-an-installer-client-stall) covers
`runner/src/commands/tools_install.rs`, `runner/src/config/gates.rs`, `runner/src/output.rs`,
`runner/src/verify/run_step.rs`, `runner/src/verify/run_step/listing.rs`,
`runner/tests/install_tier.rs`, the harness standard, threats, rulings and this plan.

The [binary cache trial](#can-a-binary-change-without-a-version-change) covers
`runner/src/commands/{tool_probe,tools_install,verify/pins}.rs`,
`runner/src/config/{tools,tools/tool}.rs`, `runner/src/{hash,hash/sha256}.rs`,
`runner/tests/no_vcs.rs`, the harness standard, threats, rulings and this plan.

The [setup probe trial](#can-a-setup-probe-block-ci) covers `runner/src/commands.rs`,
`runner/src/commands/{doctor,init,tool_probe,tools_install,verify/pins}.rs`,
`runner/tests/install_tier.rs`, the harness standard, threats, rulings and this plan.

The [probe deadline trial](#can-a-version-command-block-verification) covers
`runner/src/commands/verify.rs`, `runner/src/commands/verify/pins.rs`, `runner/src/config/tools.rs`,
`runner/src/verify/run_step.rs`, `runner/src/verify/run_step/listing.rs`, `runner/tests/ci_base.rs`,
the harness standard, threats, rulings and this plan.

The [version trial](#can-steps-share-a-tool-version-check) covers `runner/src/commands/verify/pins.rs`,
`runner/src/config/tools.rs`, `runner/src/commands/doctor.rs`, `runner/tests/no_vcs.rs`, the harness standard, threats, rulings and this plan.

The installed runner trial covers `runner/src/config/project/{extra,trusted}.rs`, `runner/src/sync.rs`,
`runner/src/sync/{ci,codeowners}.rs`, `runner/src/commands/upgrade.rs`,
`tools/ci_runner.py`, `tools/test_ci_runner.py`, the tool threat model, CI tools guide,
design, rulings and this plan. Compare a clean source install with a private copy.
Plant a wrong binary and an old revision. Check the generated commands and the next step.

The [nextest trial](#can-a-test-outlive-nextest) covers `runner/src/verify/run_step.rs`, `runner/src/bin/step-probe.rs`,
`runner/tests/ci_base.rs`, the harness standard, the threat model, this plan and the rulings.

The [native cache trial](#can-a-cache-hit-change-a-native-object) covers `tools/probe_native_cache.py`, `tools/bounded_output.py`,
`tools/test_probe_native_cache.py`, the CI tools guide, the tool threat model, this plan and the rulings.

The [held settings trial](#can-a-clean-sync-keep-an-older-runner) covers `runner/src/sync.rs`,
`runner/src/commands/{sync,upgrade}.rs`, `runner/src/commands/upgrade/tests.rs`, `runner/tests/first_run.rs`,
the guide, the install runbook, the upgrade skill, this plan and the rulings.

The [branch install trial](#can-the-branch-install-use-the-same-profile) covers `harness/project.toml`, this plan,
the design, the rulings and the next sync of `.github/workflows/ci.yml` and `.github/workflows/scheduled.yml`.

The [Linux release trial](#can-linux-use-pinned-tool-releases) covers `tools/ci_releases.py`, its TOML catalog,
`tools/test_ci_releases.py`, `tools/THREATS.md`, `docs/guide/ci-tools.md`, the rulings and this plan.

The [Dream trial](2026-12-13-dream.md#paths) lists its files.

The [Dream study](../../research/measurement/2026-12-13-context.md) covers the research note, results, this plan and the rulings.

The permission trial covers `tools/compare_permissions.py`, its test, the guide, the owner queue, this plan and the rulings.

The settings report covers `tools/probe_protection.py`, `tools/test_probe_protection.py`, the guide, the rulings and this plan.

The inventory trial covers `tools/check_provenance.py`, `tools/test_check_provenance.py`, `tools/bounded_output.py`,
`tools/ci_checkouts.py`, `docs/guide/acceptance.md`, the rulings and this plan.

The review trial covers `tools/score_reviews.py`, `tools/test_score_reviews.py`, `template/.agents/skills/review-change/SKILL.md`,
`docs/research/measurement/*.md`, `docs/rulings.md` and this plan. Keep session records outside every repository.

The local comparison also covers `README.md`, `docs/guide/README.md`, `docs/guide/short-agent-map.txt` and
`docs/research/measurement/results/*.md`. Check the guide with `tools/probe_local_checks.py` and `tools/test_probe_local_checks.py`.

The [workspace trial](#can-a-workspace-share-one-standards-folder) adds `packs/docs/project/docs/layouts.md` and `tools/test_compare_standards.py` to the lookup paths.

The offline lookup covers `tools/read_standard.py`, `tools/test_read_standard.py`, `tools/compare_standards.py`, the guide, the rulings and this plan.

The [interruption trial](#can-a-stopped-verifier-change-a-later-result) adds `tools/probe_interruption.py`, `tools/test_probe_interruption.py`,
`template/.agents/skills/debug-a-failure/SKILL.md` and the guide to the delivery and concurrency paths.

The concurrency trial covers `tools/probe_fixtures.py`, `docs/owner-queue.md`, `docs/rulings.md` and this plan.

The setup trial covers `README.md`, `docs/guide/README.md`, `packs/docs/project/docs/runbooks/install-harness.md`,
`docs/design.md`, `docs/rulings.md`, `docs/owner-queue.md` and this plan.

The [settings trial](#can-an-installation-fail-after-it-writes-the-lock) adds `tools/check_existing.py` and `tools/test_check_existing.py` to the setup paths.

The [base build trial](#can-the-base-runner-build-faster-with-private-output) adds `runner/Cargo.toml`,
`runner/src/verify/base.rs` and `runner/src/commands/verify/base_run.rs` to the two-revision paths.

The [two-revision trial](#can-listing-tests-replace-the-pr-binary) covers `runner/src/checks/test_integrity/listing.rs`,
`runner/src/bin/step-probe.rs`, `runner/tests/ci_base.rs`, the design, the rulings and this plan.

The [restore trial](#can-a-fresh-target-still-run-the-old-test) adds `docs/design.md`, `runner/src/verify/run_step.rs`,
`runner/src/commands/verify/base_run.rs`, `runner/src/sync/ci.rs` and the `verify_runner`, `lints` and `packs_e2e` tests in `runner/tests/`.

The path dependency trial adds `tools/probe_cargo_paths.py` to the Cargo paths below.

The Cargo trial covers `tools/probe_cargo_scope.py`, `tools/cargo_scope_output.py`, `tools/test_probe_cargo_scope.py`,
`template/.agents/skills/ship-a-change/SKILL.md`, `docs/owner-queue.md`, `docs/rulings.md` and this plan.

The [checkout trial](#did-both-jobs-check-out-the-preview) adds `tools/ci_checkouts.py`, `tools/test_ci_checkouts.py`
and `runner/tests/ci_base.rs` to the CI link trial. See [T-03](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/THREATS.md#t-03) for the limits of the timing check.

The CI link trial covers `tools/probe_merge.py`, `tools/test_probe_merge.py`, `tools/test_merge_record.py`, this plan and `docs/rulings.md`.

The delivery trial covers `tools/report_gate.py`, `tools/test_report_gate.py`, `docs/guide/README.md`, `tools/probe_gate_reports.py`, `template/.agents/skills/ship-a-change/SKILL.md`, this plan and `docs/rulings.md`.

## Steps

- [x] Compare five merged pushes in the [push trial](#did-the-required-status-rule-pass-when-the-pull-request-merged). Repeat with the wrong rule suite.
- [x] Compare the [client reads](../../research/measurement/results/2026-12-13-delivery.md) in fresh folders.
  Use `claude -p --safe-mode --no-session-persistence --strict-mcp-config --tools Read --allowedTools Read --permission-mode dontAsk --output-format stream-json --verbose --effort low`
  and `codex exec --ephemeral --ignore-user-config --sandbox read-only --skip-git-repo-check -c 'model_reasoning_effort="low"' --json -`.

- [x] Compare both orders of the delivery skill with both texts. Preserve commands and links.
  Run `python3 -B tools/probe_gate_reports.py`, `python3 -B tools/probe_cargo_paths.py` and `python3 -B tools/probe_template.py`.

- [x] Compare the [retained steps](#can-valid-files-disagree-about-a-tool) with the tool pins.
  Run `python3 -B -m unittest tools.test_check_existing` and repeat in a Linux container.

- [x] Run `python3 -B tools/probe_cargo_paths.py -v`. Require all eleven checks to pass.
  Compare a nested unit with a root package. Check each report before and after repair.

- [x] Stop a verifier and let its worker write an earlier JUnit result after the retry writes a failure.
  Run `python3 -B tools/probe_interruption.py --junit` directly and with `--isolate`. Repeat three times.
  Expect a false pass with the shared path. Require failure with a separate path and a pass after repair.
  Check direct and workspace runs. Reject incomplete evidence. Compare other inputs in a separate trial.

- [x] Compare mixed and fresh Python workers with each assignment of two tests.
  Run `python3 -B tools/probe_gate_reports.py WorkerPool`.
  Require both test IDs and their worker, loaded build and result.
  Expect a mixed pool to miss one fault or retain one failure. Reject any such result from a fresh pool.
  Repeat three times. Compare with a separate native build in each environment.

- [x] Compare restored Python inputs with and without a private bytecode cache.
  Run `python3 -B tools/probe_local_checks.py GuideExamples.test_python_restore`.
  Expect both consumers to detect the defect in each of three trials. Reject a missing test or a failure after repair.
  Evaluate a different change in separate environments.

- [x] Compare [retries after interruption](#repeat-the-interruption-trial) with shared and separate outputs.

- [x] Check [Python consumers](../../research/measurement/results/2026-12-13-shared-python.md#can-the-fast-check-miss-a-consumer).
  Run `python3 -B tools/probe_local_checks.py GuideExamples.test_python_consumer` and `python3 -B tools/probe_template.py`.

- [x] Check [a squash from another checkout](#can-a-second-checkout-confirm-a-squash-without-the-original-file).

- [x] Replay historical defects. Check disputed grades separately with `python3 -B -m unittest tools.test_score_reviews`.

- [x] Compare [merge settings](#can-a-successful-job-establish-the-review-settings). Run `python3 -B -m unittest tools.test_probe_protection`.

- [x] Check [existing settings](#can-an-installation-fail-after-it-writes-the-lock). Run `python3 -B -m unittest tools.test_check_existing`.
- [x] Compare [both CI checkouts](#did-both-jobs-check-out-the-preview). Run `python3 -B -m unittest tools.test_ci_checkouts`.
- [x] Check [authority changes](#can-a-shorter-guide-lose-an-owner-decision). Run `python3 -B -m unittest tools.test_compare_standards`.
- [x] Compare independent standards. Run `python3 -B -m unittest tools.test_compare_standards`.
- [x] Check [excluded packages](#can-an-excluded-package-break-a-workspace). Run `python3 -B tools/probe_cargo_paths.py -v`.
- [x] Check [local rule excerpts](#can-an-agent-find-a-local-rule-offline). Run `python3 -B -m unittest tools.test_read_standard`.
- [x] Compare [run scope and counts](#which-run-describes-the-commit). Run `python3 -B tools/probe_gate_reports.py`.
- [x] Compare [pull request links](#can-two-pull-requests-use-the-same-commits) with identical commits.
  Run `python3 -B -m unittest tools.test_probe_merge tools.test_merge_record`.
- [x] Check paired scoring with seeded errors. Run `python3 -B -m unittest tools.test_score_reviews`.
- [x] Check the installed core and a broken link. Run `python3 -B tools/probe_template.py`.
- [x] Repeat review with fresh changes across files and matching controls. Use the [separate grade files](../../research/measurement/2026-12-13-review-trial.md#score-a-new-trial-with-separate-grade-files).
- [x] Compare the three local setups. Check the example against the trial input with `git show 54dd43e:docs/guide/short-agent-map.txt | cmp - "$SHORT_INPUT"`.
- [x] Repeat the [two builds](../../research/measurement/2026-12-13-ci-builds.md#repeat-the-short-comparison) on Linux with a valid change and a fault.
- [x] Compare [review histories](#can-two-matching-diffs-omit-a-change). Run `python3 -B -m unittest tools.test_probe_local_checks.ReviewHistoryTest`.
- [x] Check [index changes during recovery](#can-the-index-change-during-recovery). Run `python3 -B -m unittest tools.test_probe_local_checks.IndexRecoveryTest`.
- [x] Check [recovery before an upgrade](#can-an-upgrade-restore-the-wrong-content). Run the focused examples below.
- [x] Check the [installed instructions](#can-an-installation-pass-without-its-instructions), the examples and their isolation. Run `python3 -B -m unittest tools.test_probe_local_checks` and `python3 -B tools/probe_local_checks.py`.
- [x] Select shared inputs for the next comparison. Run `python3 -B tools/probe_units.py --units 512 --files 32` as a control.
- [x] Compare Cargo selections with `python3 -B tools/probe_cargo_scope.py`. Check the [expected exit codes](#can-a-shared-input-hide-a-cargo-failure).
- [x] Repeat the [restore trial](#can-all-units-pass-with-an-old-test-binary) with default and separate build folders.
- [x] Repeat both edits after an upgrade. Follow the [snapshot trial](#can-an-upgrade-keep-a-false-pass).
- [x] Reproduce the loss with `python3 -B tools/probe_fixtures.py`. Record the control and the exit code below.
- [x] Run `python3 -B tools/probe_fixtures.py` in each [private helper copy](#can-a-repair-change-the-project-name).
  Compare the exit codes with the original probe.
- [x] Run the [quick start](../../../README.md#1-install-the-runner-once-per-machine) in an empty home folder.
  Check `harness doctor`. Repeat each shell example with a failed clone, build and version check.
- [x] Run `harness tools install --tier fast` and `harness verify fast` in three fresh Git projects.
  Check each test row before, during and after a fault.

- [x] Run `cargo test --locked --offline --lib parsers::` and
  `cargo test --locked --offline --test no_vcs junit_summary` in `runner/`.
- [x] Check nextest report isolation in `runner/` with
  `cargo test --locked --offline --lib --test no_vcs nextest_store`.

## Gates

Run `harness verify fast` and `harness verify full`. Check the required job for the reviewed head.

## Progress

- 2026-12-13. The [push trial](#did-the-required-status-rule-pass-when-the-pull-request-merged) matched two passes and three bypasses. Verify a blocked protected edit next.
- 2026-12-13. Dream rejected [mixed file versions](2026-12-13-dream.md#can-two-scans-miss-edits-inside-one-folder).
  Next, verify CI results at merge time for the first adopter.

- 2026-12-13. Dream rejected [mixed reads](2026-12-13-dream.md#can-two-scans-agree-on-a-pair-that-never-existed) across two folders.
  Next, test file changes within one folder.

- 2026-12-13. Both clients missed a [new correction](2026-12-13-dream.md#can-a-new-correction-invalidate-a-saved-list) during reuse.
  Next, test interruptions and concurrent changes in large folders.

- 2026-12-13. The [client trial](../../research/measurement/results/2026-12-13-delivery.md) verified the request digests.
  Next, test a second question after the source changes in a live conversation.

- 2026-12-13. The [delivery trial](#how-much-of-the-delivery-skill-does-a-reader-need) compared both section orders.
  Next, measure which sections each client reads on a repeat visit.

- 2026-12-13. The [repeat trial](2026-12-13-dream.md#does-the-same-lookup-still-apply) checked date changes. Next, measure decisions after new sources arrive.
- 2026-12-13. The [correction trial](2026-12-13-dream.md#can-a-reader-find-a-later-correction) found a cost for dense links. Next, test changes without links.
- 2026-12-13. The [Dream reader](2026-12-13-dream.md#verdicts) locates evidence. Next, measure decisions with unseen questions.

- 2026-12-13. The [handoff trial](../../research/measurement/results/2026-12-13-context.md) is complete. Next, test a read-only index on unseen questions.

- 2026-12-13. The [permission trial](#can-an-installation-change-project-permissions) found four missing prompts.
  Two restored entries also matched deny entries. Next, check effective decisions in both clients.

- 2026-12-13. The [local report](#can-a-short-report-name-the-omitted-checks) identified 28 skipped and ten deferred checks.
  Next, compare each delivery claim with the actual records in the adopter trial.

- 2026-12-13. The [measure notes trial](#can-an-excerpt-lose-an-exception) found ten omitted details.
  The comparison now flags edits to the notes. Next, check decisions on local exceptions with independent readers.

- 2026-12-13. The [ordered comparison](#can-the-checker-compare-one-step-at-a-time) kept all 1,050 findings in the count.
  Peak Python allocations fell by 87% at 400 units. Next, measure the runner and the complete command near the file limit.

- 2026-12-13. The [folder preview](#can-a-preview-find-conflicts-before-installation) matched 50 installations in three series.
  It also identified nine local tool changes. The mixed trial reached the file limit. Next, test how to compare large files with bounded memory.

- 2026-12-13. The [step comparison](#can-valid-files-disagree-about-a-tool) found six missing pins.
  Six of eight mixed installations also had missing pins after installation.
  The [upgrade trial](#can-a-preview-find-conflicts-before-installation) checks shared keys.

- 2026-12-13. The [nested Rust trial](#can-a-nested-rust-test-pass-without-its-report) restored four missing reports.
  In [concurrent builds](#can-two-projects-run-the-same-binary-with-separate-reports), 18 of 72 direct nextest runs used the wrong binary.
  On macOS, the verifier and the excluded libraries each ran the wrong binary in 6 of 24 checks.
  Next, repeat with linked Git worktrees on Linux.

- 2026-12-13. A [late report](#can-a-retry-use-another-attempts-report) hid the failure in both routes.
  Two projects also shared one report through links. Next, check which report paths an installed workspace can share.

- 2026-12-13. A [mixed pair](#can-a-complete-test-report-hide-an-old-worker) missed 15 faults and retained 15 failures after repair.
  Next, interrupt one worker. Check whether a late result can replace a retry for the same test.

- 2026-12-13. A [private Python cache](#can-python-run-old-code-after-a-fast-edit) exposed stale imports.
  Next, test a project with several worker environments and a compiled extension.

- 2026-12-13. The [late write](#can-a-stopped-verifier-change-a-later-result) gave a false pass on both systems.
  Next, examine recovery with linked worktrees that use the same build folder.

- 2026-12-13. The [local comparison](../../research/measurement/results/2026-12-13-shared-python.md) kept the skills and checks constant.
  Next, compare changes across several levels of dependencies. Define ambiguous input types before scoring.

- 2026-12-13. The [handoff trial](#can-a-second-checkout-confirm-a-squash-without-the-original-file) verified ten squashes in a clean clone.
  Next, have a separate team retain the digest before merge and compare the result afterward.

- 2026-12-13. The [historical trial](../../research/measurement/results/2026-12-13-historical-review.md) confirmed a shared false alarm.
  Next, compare reviews of complete changes. Keep the tests and grader decisions separate.

- 2026-12-13. The [settings trial](#can-a-successful-job-establish-the-review-settings) confirmed the review gap.
  Next, compare a real team’s settings with a protected change.

- 2026-12-13. The [paired reviews](../../research/measurement/results/2026-12-13-review-locations.md) showed that a correct finding can cite the wrong line.
  The historical trial timed the quote lookup. The time to assess a finding remains unknown.

- 2026-12-13. The [unit trial](#can-installation-succeed-with-a-broken-ci-path) found two broken CI folder changes.
  The optional check identified all 512 affected units. Next, test both hosted jobs after the owner reviews OQ-007.

- 2026-12-13. The [inventory check](#can-one-inventory-gap-hide-another) reported eight types of gaps together.
  Next, review changed content behind names that still match.

- 2026-12-13. The [Cargo recovery trial](#can-recovery-checks-share-temporary-files) caught two false passes in each shell.
  Two tests in one step still shared a file. Next, check how a project reserves its test paths.

- 2026-12-13. The [isolated repeat](#can-a-clean-gate-describe-a-temporary-edit) matched the committed input in eight runs.
  Next, measure the cost on a large project with shared build outputs.

- 2026-12-13. The [authority trial](#can-a-shorter-guide-lose-an-owner-decision) detected nine edits. Next, check a real local rewrite against its original.

- 2026-12-13. The [workspace trial](#can-a-workspace-share-one-standards-folder) ruled out shared files. Next, measure which rules a team reads across units.

- 2026-12-13. The [paired trial](../../research/measurement/2026-12-13-review-trial.md) finished.
  `python3 -B -m unittest tools.test_score_reviews` reported `OK`.
  Next, select fresh changes for step 3. Record the model and runner revision before the trial.
- 2026-12-13. The [local comparison](../../research/measurement/results/2026-12-13-short-map.md) finished.
  `python3 -B tools/probe_template.py` checked the installed core. `SHORT_INPUT` names the private copy of the short file.
  Next, test changes that cross units. Distinguish the effect of the map from the effect of available skills.
- 2026-12-13. The [fixture probe](#repeat-the-collision-without-running-the-suites) reported loss in 5/5 pairs.
  The new checks rejected three incomplete repairs. Independent review found a missing check for names across processes.
  The repeat trial caught changes to both names. Review [OQ-003](../../owner-queue.md) before changing the runner.
- 2026-12-13. Both shell examples stopped after each failed command. See the [installation trial](#can-a-new-user-build-the-runner).
  Next, compare a real team's first check with these small local projects.
- 2026-12-13. A workspace manifest and a shared test file each exposed a missed Cargo failure.
  Repeat the [Cargo trial](#can-a-shared-input-hide-a-cargo-failure) after the owner decides on [OQ-005](../../owner-queue.md).
- 2026-12-13. Two private changes each missed a different part of the [snapshot trial](#can-an-upgrade-keep-a-false-pass).
  Repeat both phases with the next runner candidate. Keep the trial separate from routine checks.
- 2026-12-13. The [retry tests](#can-the-tests-detect-a-missing-retry) caught the missing step in all three cases.
  Use these tests before the next comparison of runner builds.
- 2026-12-13. The [restore trial](#can-all-units-pass-with-an-old-test-binary) found four false passes with nextest.
  The direct command found all four faults. Next, measure its cost on a real workspace with a restored build.
- 2026-12-13. The [review replay](#can-two-reviews-share-a-checkout) kept 10/10 pairs separate.
  Next, grade fresh changes. Keep the input comparison separate from the grades.
- 2026-12-13. The [counter](#can-a-grade-change-sides) rejected all 500 changes to the assignments.
  The [historical trials](#which-historical-failures-can-we-use) identified a partial repair that changed the failing assertion.
  Next, select fresh cases by the failure they expose.
- 2026-12-13. The [recovery command](#can-the-recovery-command-miss-a-library-defect) detected all six faults.
  The [workspace trial](#what-does-a-fresh-build-cost-on-a-real-workspace) exposed failures outside the changed package.
  Next, compare the cost and failures on a second host.
- 2026-12-13. The [installation trial](#can-an-installation-pass-without-its-instructions) found all 14 missing files in a clone.
  Next, check which instructions agents use in a real project with local edits.
- 2026-12-13. The [recovery trial](#can-an-upgrade-restore-the-wrong-content) kept all 20 project copies when we recovered them before the upgrade.
  Next, test recovery when the index changes between commands.
- 2026-12-13. The [index trial](#can-the-index-change-during-recovery) rejected both copies that differed after the index changed back.
  Next, check a real handoff with independent evidence for the intended version.
- 2026-12-13. All four [review history tests](#can-two-matching-diffs-omit-a-change) passed.
  Independent review found a local graft that added two unrelated files. The revised diff matched all four intended files.
  Next, compare review quality on changes across files with the same inputs for both prompts.
- 2026-12-13. The [build trial](../../research/measurement/2026-12-13-ci-builds.md) met the local predictions.
  The example rejected a shared output folder. Next, compare both builds on a hosted runner with the Rust tests.

- 2026-12-13. The [CI link comparison](#can-two-pull-requests-use-the-same-commits) rejected six conflicts.
  Review found that the first change hid a late job and accepted an invalid number when both links disappeared.
  The repeat tests cover both cases. Next, compare the live link with the saved record after a squash.

- 2026-12-13. All five local readers identified the failed commit. The final reader also gave the run ID and distinguished REPORT from PASS.
  The five tests passed on macOS with Python 3.9 and 3.14 and on Linux ARM64 with Python 3.11.
  Next, compare reports with incomplete CI logs from a real project.

- 2026-12-13. Both installations returned every rule and measure. Next, compare reader decisions on exceptions outside the excerpts.

- 2026-12-13. The [path trial](#can-an-excluded-package-break-a-workspace) caught three faults in different packages.
  Next, compare the private selector with a more precise dependency graph. Measure unrelated work and missed failures.

- 2026-12-15. All three [pack repeats](#can-repeated-pack-tests-avoid-source-builds) matched 139 source results.
  The two Rust cases took about 10 seconds each with verified images. Next, time both paths on native Linux workers.
  Count installer calls and compare every step, including skips and deferrals.

- 2026-12-15. The [staged CI trial](#can-both-ci-merges-stay-in-sync) kept all 11 states in sync.
  Next, repeat with separately built runners on Linux x64 and include a branch that updates during activation.

- 2026-12-15. The [nested project trial](#can-init-change-a-parent-repository) reproduced three effects on setup.
  Next, repeat in separate CI checkouts and compare the parent Git config before and after the trial.

- 2026-12-15. The [suite timing trial](#can-two-runner-suites-finish-sooner) refused a filtered Rust run that exited zero.
  Two Linux x64 runs saved time for the pair. The [fast job replay](#does-the-split-help-the-fast-job) lost time on ARM64.
  Next, repeat the complete job on Linux x64 before any rollout.

- 2026-12-15. The [adoption trial](#did-ci-check-the-change-before-merge) found three timely successes on matching trees in ten merges.
  Next, retain records before merge and compare the final reports with the same attempts.

- 2026-12-15. Both [suite readers](#can-a-clean-case-hide-a-suite-error) rejected inconsistent clean reports.
  Next, compare fixed-path retries with an exporter that writes nothing on a second host.
- 2026-12-15. [Nextest](#can-nextest-reuse-the-build-and-isolate-the-report) reused one test executable
  across two profiles. Repeat the real exporter trial on Linux.

## Decision log

| Date | Decision | Reason |
| --- | --- | --- |
| 2026-12-13 | **Proposed.** R-186. Compare the merge with its push. | Settings alone missed three bypasses. |
| 2026-12-13 | **Proposed.** Keep folder checks optional. See [R-183](../../rulings.md). | Many folders exceed the selection limit. |
| 2026-12-13 | **Proposed.** Keep delivery evidence before recovery commands. See [R-181](../../rulings.md). | The routine procedure needs no recovery command. |
| 2026-12-13 | **Proposed.** Verify repeated queries separately. See [R-180](../../rulings.md). | A new source can change the answer. |
| 2026-12-13 | **Proposed.** Keep link search optional. See [R-179](../../rulings.md). | A correction can point back to the original. |
| 2026-12-13 | **Proposed.** Check the selected documents again. See [R-178](../../rulings.md). | The same heading can have a new condition. |
| 2026-12-13 | **Proposed.** Keep the originals. See [R-177](../../rulings.md). | The right extract depends on the question. |
| 2026-12-13 | **Proposed.** Compare two settings files privately. See [R-176](../../rulings.md). | Entry counts can hide replacements and conflicts. |
| 2026-12-13 | **Proposed.** Give the reader an explicit run. See [R-175](../../rulings.md). | The same commit can have a failed tier and a successful retry. |
| 2026-12-13 | **Proposed.** Show notes with measures. Exclude retired definitions. See [R-174](../../rulings.md). | The same row can apply to different items after an edit to the surrounding text. |
| 2026-12-13 | **Proposed.** Compare ordered steps separately after validation. See [R-173](../../rulings.md). | The report needs five examples per problem and an exact count. |
| 2026-12-13 | **Proposed.** Preview missing settings and report local overrides. See [R-172](../../rulings.md). | The runner can add steps that require different tools. |
| 2026-12-13 | **Proposed.** Compare steps with retained tool rows. See [R-171](../../rulings.md). | The runner can read the files separately and reject a reference during verification. |
| 2026-12-13 | **Proposed.** Follow the test step's configuration during recovery. See [R-170](../../rulings.md). | The default search missed the project settings. |
| 2026-12-13 | **Proposed.** Keep reports separate for every attempt. See [R-169](../../rulings.md). | The date and test ID can both match the wrong attempt. |
| 2026-12-13 | **Proposed.** Check the loaded build for each test group. See [R-168](../../rulings.md). | A new process can inherit old code. |
| 2026-12-13 | **Proposed.** Use a new Python cache after a restore or rapid edits. See [R-167](../../rulings.md). | The test IDs alone cannot identify stale bytecode. |
| 2026-12-13 | **Proposed.** Isolate outputs after an interruption. See [R-166](../../rulings.md). | The checkout lock could not prevent a late write. |
| 2026-12-13 | **Proposed.** Confirm the full test IDs for affected packages. See [R-165](../../rulings.md). | The fast check passed with a consumer outside the selected folders. |
| 2026-12-13 | **Proposed.** Check affected packages outside Cargo membership separately. See [R-152](../../rulings.md). | The wider gate missed two independent defects. |
| 2026-12-13 | **Proposed.** Read the installed files on demand. See [R-151](../../rulings.md). | The template lacks local edits. |
| 2026-12-13 | **Proposed.** Cite the exact run and separate PASS from REPORT. | A retry printed one pass with no PASS row. See [R-150](../../rulings.md). |
| 2026-12-13 | **Proposed.** Check one complete pull request link in each mode. | The same commits can occur on different branches. See [R-149](../../rulings.md). |
| 2026-12-13 | **Proposed.** Compare level 0 with level 3 on hosted CI. | Installation and the base build took more than half of most jobs. See [R-148](../../rulings.md). |
| 2026-12-13 | **Proposed.** Require one merge base and use the original Git objects. | A short history can hide a change. See [R-147](../../rulings.md). |
| 2026-12-13 | **Proposed.** Check the index entry and the recovered file separately. | A change of permission can leave the content intact. A temporary change can leave both readings equal. |
| 2026-12-13 | **Proposed.** Check the source of each missing file before an upgrade. | A template copy can pass the gate without a project requirement. |
| 2026-12-13 | **Proposed.** Link the core instructions from the installation guide. Check the Git listing after staging. | The links check can see files that a clone will lack. |
| 2026-12-13 | **Proposed.** Keep the reviewer. Test the handoff separately. | The trial did not distinguish the prompts. A correct finding can cite the wrong line. |
| 2026-12-13 | **Proposed.** For a local folder with good checks, try the native command first. | The short and full setups used more tokens on these tasks. |
| 2026-12-13 | **Proposed.** Give each fixture its own folder. See [R-135](../../rulings.md). | The second process can replace the first process’s files. |
| 2026-12-13 | **Proposed.** Reserve the parent folder. See [R-136](../../rulings.md). | The project name affects generated files. |
| 2026-12-13 | **Proposed.** Build from the runner folder. Stop on failure. See [R-137](../../rulings.md). | Another compiler can reject the build. An older runner can hide a failure. |
| 2026-12-13 | **Proposed.** Check all crates for shared inputs when the workspace has a root package. See [R-138](../../rulings.md). | The root can hide a change from a member. |
| 2026-12-13 | **Proposed.** Test an old false pass and a new edit after repair. See [R-139](../../rulings.md). | The snapshot can hide the first failure. A check of all files on upgrade can hide the next selection error. |
| 2026-12-13 | **Proposed.** Check restored Cargo inputs with a separate build. See [R-140](../../rulings.md). | The selected tests can still run an old binary. |
| 2026-12-13 | **Proposed.** Separate review inputs. See [R-141](../../rulings.md). | The second task can replace the first before the reviewer starts. |
| 2026-12-13 | **Proposed.** Match grades by thread. See [R-142](../../rulings.md). | The same header can conceal an exchange of the prompt results. |
| 2026-12-13 | **Proposed.** Repeat the library examples and Clippy after recovery. See [R-143](../../rulings.md). | The cached gate and a fresh nextest run both missed a broken example. |
| 2026-12-15 | **Proposed.** Check suite error counts before accepting a pass. | [R-303](../../rulings.md) covers both readers and preserves failed attempts. |
| 2026-12-15 | **Proposed.** Separate nextest reports by request. | [R-304](../../rulings.md) leaves project and build settings intact. |

## Not in scope

This trial does not change policy, merge authority, dependencies or CI settings.

## Verdicts

| Change | Before → after | Verdict | Why |
| --- | --- | --- | --- |
| [push trial](#did-the-required-status-rule-pass-when-the-pull-request-merged) | Settings → one historical push | helped | Identified three bypasses. Future enforcement remains open. |
| Separate recovery file | [File comparison](../../research/measurement/results/2026-12-13-delivery.md#why-keep-one-file) | hurt | Both clients used more tokens and time. Discard the split. |
| Add a reading hint | [Range comparison](../../research/measurement/results/2026-12-13-delivery.md#can-a-reading-hint-avoid-a-second-request) | hurt | The stale hint required another read. Discard the hint. |
| Supply text and change the opening | [Trial P](../../research/measurement/results/2026-12-13-delivery.md#what-worked) | confounded | Both groups used the same files. The opening changed too. |
| Supply text with the same opening | [Trial S](../../research/measurement/results/2026-12-13-delivery.md#what-worked) | hurt | One reply failed the exact format. Discard this variant. |
| Move recovery after reporting | 2,203 → 1,058 words through reporting | helped | Same text. The reader can stop earlier for routine delivery. |
| Revise the delivery skill | 2,203 → 2,091 words overall | helped | The revised text includes evidence for folders without Git. Routine reading grew by 14 words after the move. |
| Delivery decisions | One reader, revised questions | confounded | No matched speed or accuracy comparison. |
| Keep only the latest record | Current → historical question | rejected | The [results](../../research/measurement/results/2026-12-13-context.md) show where the record lacks evidence. |
| Compare existing permission entries | 4 missing prompts, 2 exact conflicts after restoration | helped | The report identifies positions without printing commands. |
| Identify omissions in saved runs | 38/38 with step and reason | local result | This measures the reader. A person still has to use the result. |
| Compare notes with measures | 1/11 → 11/11 edits detected | helped | The edits changed scope without changing a row. |
| Show measure notes | 86 → 103 words per ID at the median with all packs | tradeoff | The longer output includes ten selected details. We have no measure of decision quality. |
| Compare one step at a time | 7.70 → 1.03 MB at 400 units | helped | The comparison kept the input bytes. This measures Python allocations only. |
| Preview folder settings | 50/50 predictions matched in three series | agreement only | These comparisons measure agreement with installation. We have no measure of team performance. |
| Check retained pins | 0/6 → 6/6 missing pins found | helped | The optional check compares the actual tool keys in both files. |
| Nested Rust recovery | 0/4 → 4/4 repair reports | helped | Each run read the project settings. The map added 75 words. |
| Separate JUnit paths | 0/12 → 12/12 faults detected | helped | The earlier worker kept its own report path. |
| Retry instructions | 40,667 → 40,783 core words | not measured | One reader found a gap for absolute paths. We have no performance comparison. |
| Fresh workers after installation | 15/30 → 30/30 faults detected | helped | The repeat also removed 15 false failures after repair. |
| Worker instructions | 40,582 → 40,667 core words | not measured | Review found missing triggers for native builds and workers that retain code. We lack a comparison of agent performance. |
| Private Python cache | 0/45 → 45/45 module defects detected | helped | This excludes the separate worker with `-E`. That worker needed a fresh copy. |
| Python delivery text | 40,395 → 40,582 core words | not measured | One reader identified both the cache and worker checks. We have no comparison with the previous text. |
| Isolate the retry output | 0/24 → 24/24 defects detected | helped | The worker used the old output path in both trials. |
| Delivery and debug skills | 40,264 → 40,395 core words | confounded | One reader per version. Only the second specified fresh build files, a new snapshot and the path filter. |
| Longer local instructions for shared code | 4/4 → 4/4 omitted tests run | no effect | Both versions found both failures. Keep the ten lines. |
| Delivery skill for all languages | 40,250 → 40,264 core words | not measured | A fresh reader identified the omitted test and the repeat procedure. We lack a comparison with the previous skill. |
| Quote lookup in the review skill | [Citation replay](../../research/measurement/results/2026-12-13-review-locations.md#how-we-checked-the-locations) | not measured | We measured the lookup. We have no comparison with manual checking under the earlier instructions. |
| Layout guide | 1,029 → 897 words | helped | Same headings and root commands. The guide now explains how shared edits affect both copies. Reader outcomes remain unmeasured. |
| Cargo delivery instructions | 0/5 → 5/5 specific actions | confounded | One reader per version. The wider gate alone caught one of three faults. |
| Rule lookup | 9,158 → 156 words | helped | Less text for the first lookup. The reader still needs the surrounding requirements. |
| Review action and reporting steps | 3/3 → 3/3 correct decisions | confounded | One session per version used the same reports. We did not record cost for these two sessions. |
| Include the plan in the task file | No comparison | not measured | The sessions started after the review. |
| Full setup → short example | Same acceptance on the local tasks, lower token count | confounded | Skills and checks also changed. Native used 18,019 fewer tokens than short. See the [totals](../../research/measurement/results/2026-12-13-short-map.md#result). |
| Python setup guidance | Fallback fails → shared environment passes | not measured | We tested the commands. We did not compare readers of the two guides. |
| Fixture probe | 0/3 → 3/3 incomplete repairs detected | helped | Both versions passed the control with separate parent folders. |
| Names across processes | 0/3 → 3/3 additional changes detected | helped | The first revision checked names only in one process. |
| Private runner changes | 25/65 → 0/65 failed pairs | confounded | Several helpers changed together. The test schedule can vary. |
| Execute permission after recovery | 0/1 → 1/1 changed mode detected | helped | The earlier content check accepted the same bytes. This comparison covers the commands and checks only. |
| Recovery before upgrade | 0/20 → 20/20 matching copies per system | helped | The commands recovered known versions. The installation guide grew by 109 words. |
| Core links | 0/14 → 14/14 missing files in a clone | helped | The guide grew by 120 words. The check still accepts empty files. |
| Setup examples | 8/16 → 16/16 correct shell results | helped | Both shells now stop after a failed clone or build. The template runbook adds 39 words. |
| Build from the runner folder | Exit 101 → 0 | helped | The same machine picked up the pinned compiler. These timings do not measure other toolchains. |
| Cargo command in the delivery skill | 0/2 → 2/2 planted faults detected | helped | The wider command caught both failures in the Git workspace with a root package. The instruction adds 30 words. We tested the commands directly. |
| Cargo trial with an old snapshot | 1/2 → 2/2 incomplete changes detected | helped | The original trial missed a change that corrected only selection. The new trial also checked the retry. |
| Cargo command for member paths with different capitalization | 0/1 → 1/1 failure detected | helped | The default missed the edited member. The wider check failed and passed after repair. We compared the commands. The skill grew by eight words. |
| Remove the retry in a temporary copy | 0 → 3 tests or subtests failed | helped | The tests now check the order of the commands before and after each repair. |
| Direct test after a restore or a link change | 0/4 → 4/4 faults detected | helped | The command caught the fault with both folder settings. The comparison covers commands on one Mac. |
| Documentation tests and Clippy in the recovery command | 0/2 → 2/2 additional faults detected | helped | The delivery skill adds 56 words. Ordinary changes keep the same checks. |
| [Report the run scope](#which-run-describes-the-commit) | 4/8 → 6/8 details | confounded | One reader per version. All five identified the failed commit. The delivery skill grew by 146 words. |
| Compare one pull request link with both branches and repositories | 0/6 → 6/6 conflicts detected | helped | The [offline trial](#can-two-pull-requests-use-the-same-commits) used the same commits. It added no GitHub request. |
| Compare saved results with both build reports | 3/7 → 7/7 changes detected for each outcome | confounded | I changed several checks together. The [replay](../../research/measurement/2026-12-13-ci-builds.md#can-a-damaged-record-pass-the-example) used reconstructed fields. |
| Compare review histories | 0/4 → 4/4 bad inputs stopped or corrected | helped | The control and the retry passed. The trial tested the diff only. |
| Review folder per shell | 0/10 → 10/10 pairs intact | helped | Different paths kept both tasks. We compared the bytes before any model read them. |
| Show the submodule ID in the diff | 1/2 → 2/2 changes visible | helped | Comparing the diff with a second copy missed the same change twice. |
| Check disagreement for both prompts and run the original command | 11/14 → 14/14 changes detected | helped | The first tests checked disagreement only for the comparison prompt. |

## Lessons

A configured rule can allow exceptions. Use [probe_protection.py](../../../tools/probe_protection.py) as in the [push trial](#did-the-required-status-rule-pass-when-the-pull-request-merged).

For a short question about `ship-a-change/SKILL.md`, count all reads. See the [paired requests](../../research/measurement/results/2026-12-13-delivery.md#what-worked).

For a skill with rare recovery steps, put their triggers first. See the [delivery comparison](#how-much-of-the-delivery-skill-does-a-reader-need) for `ship-a-change/SKILL.md`.

**Hypothesis.** When a reviewer gives a wrong location, use the source check in `review-change/SKILL.md`.
The lookup can find a unique line in a committed file. In the next trial, compare the lookup with manual checking.
Count corrected locations and any valid blocker that the agent drops.

**Local comparison (hypothesis).** If a project has its own check command, confirm that it detects a seeded fault.
Then try the local procedure in `docs/guide/README.md`. The cost comparison does not establish a benefit for larger projects.

## Local engineering trials

### How much of the delivery skill does a reader need?

Compare `template/.agents/skills/ship-a-change/SKILL.md` at `c8c97fe` with this revision on macOS ARM64.
Split before each level-two heading. Keep the introduction first.
In each order, count whitespace-separated words through the last required section.
Include Start, Check and deliver, Check test reports, Merge on GitHub and Reporting in every case.

| Additional sections | Original | Move only | Revise only | Both |
| --- | ---: | ---: | ---: | ---: |
| None | 2,203 | 1,058 | 2,091 | 1,072 |
| Python | 2,203 | 1,307 | 2,091 | 1,286 |
| Interruption and disputed check | 2,203 | 1,827 | 2,091 | 1,762 |
| Disputed check alone | 2,203 | 1,827 | 2,091 | 1,762 |
| Cargo or whole file | 2,203 | 2,203 | 2,091 | 2,091 |

I also compared all 24 orders of the four recovery sections. I counted each row above once.
Putting disputed checks before interruptions gave the smallest sum, 7,888 words.
I kept the isolation warning before the retry command. Of the 12 orders with that constraint, the current order gave the smallest sum, 7,973.
These equal weights describe the experiment. We have no team frequencies.

The whole file fell from 14,540 to 14,269 bytes. A client that loads it all saves only 112 words.
The three shell blocks match byte for byte. All original headings, inline commands and link targets remain.
Five damaged copies lost a flag, merge guard, link, heading or build variable. The comparison detected all five.

A reader identified the late writer and skipped retry. The same reader found no way to match a folder review to a run.
The new case changed one five-byte file between fast and full. Both passed with different SHA-256 values.
Keep both snapshots. Compare reviewed inputs with each isolated run. Equal final hashes can miss a temporary edit.

The first review found two lost conditions. A second invocation must reuse the worktree.
A retry without Git must preserve options and unit coverage. New cases failed on both omissions.
A separate copy without the instruction to repeat review also failed the new check.

The two procedure probes passed 21 and 10 cases on macOS. Linux ARM64 passed 14 selected cases.
No Windows run, team trial or timing comparison. The 15,000-word goal remains open.

### Can Python run old code after a fast edit?

Yes. At `3a80931`, the installed Python pack reported two passes on a broken module.
The tests used the module directly and through a second module.
The IDs were `direct/test_direct.py::test_quantity` and `indirect/test_indirect.py::test_quantity`.
Each new JUnit report included both class and method pairs.
The [private cache procedure](../../../template/.agents/skills/ship-a-change/SKILL.md#check-restored-python-inputs) exposed both failures.

[Python checks the size and time](https://docs.python.org/3/reference/import.html#cached-bytecode-invalidation) for timestamp caches.
[CPython 3.12](https://github.com/python/cpython/blob/3.12/Lib/importlib/_bootstrap_external.py) uses whole seconds.
`-B` alone left the false pass intact. A [new cache path](https://docs.python.org/3/library/sys.html#sys.pycache_prefix) changes where Python reads bytecode.
The default [step environment](../../../runner/src/verify/run_step.rs) excludes `PYTHONPYCACHEPREFIX`. See [OQ-009](../../owner-queue.md).

Repeat on macOS with the [cached tools](../../research/measurement/results/2026-12-13-short-map.md#repeat-the-guide-examples).

```sh
python3 -B tools/probe_local_checks.py GuideExamples.test_python_restore
```

The trial compares two results. Success means that the probe reproduced the false pass and the correction.
It checks both IDs, the failed assertion and a new private folder for each retry.
The ordinary commands missed both failures. The probe verifies the installed example and runs each program with separate arguments.
I also ran the example in a shell. It preserved an exported `cache` on success, assertion failure and folder creation failure.
Three probe runs took 6.6 to 6.9 seconds each. All six retries caught 31 instead of 30. All six passed after repair.
A separate trial set the modification times 800 ms apart within one second. It gave the same results in three runs.

#### Separate evaluation

I changed a discount calculation. Each case used a separate environment. Each test expected 17 and the fault gave 16.
I kept the file size and time. I ran each case three times per interpreter with pytest 9.2.0.
The macOS interpreters were CPython 3.11.13, 3.12.12, 3.13.7 and 3.14.7. Linux used CPython 3.11.2 in a container.
Both hosts used ARM64. Each environment had its own `test_order.py::test_discount`.
The four runs per case covered valid input, the fault with both commands and the repair.
All 300 results included that ID and a status. No ID was missing.
The table counts detected failures in direct commands.

| Location of change or use | Ordinary pytest | Private cache |
| --- | ---: | ---: |
| Test file itself | 15/15 | 15/15 |
| Module with direct import | 0/15 | 15/15 |
| Module behind a second import | 0/15 | 15/15 |
| Child interpreter | 0/15 | 15/15 |
| Child interpreter with `-E` | 0/15 | 0/15 |

All 75 valid controls passed. All 75 commands after repair returned success.
The 15 results with `-E` cannot establish repair because the same commands missed the fault.
For the 36 macOS imports and child runs without `-E`, median time rose from 0.17 to 0.68 seconds.
The commands ran in a fixed order. Other tests ran concurrently. The times include startup and failure reports.

The child with `-E` ignored the variable. In separate folders without bytecode, all 15 cases caught the failure and passed after repair.
A clean folder still requires the correct build. In six macOS trials I deliberately installed a previous wheel with the same version.
All six passed on the old build and failed on the changed build. All six passed after repair.
These trials exclude native extensions, Windows, remote workers and real team data.

### Can a nested Rust test pass without its report?

Yes. With the standard Rust pack, use the [recovery command](../../../template/.agents/skills/ship-a-change/SKILL.md#check-restored-cargo-inputs)
from the test step's folder. Keep its explicit nextest configuration.
The unit's report stays under its own `target` folder when the build moves.

**Prediction.** With the step path, `sh` and `zsh` each produce a report for each unit.
Reject the change if any fault passes, a repair fails or an expected report has the wrong package, test or result.

**Selection and builds.** At `8a7b5e6`, I created Rust packages under `apps/` and used `init --layout monorepo` without Git.
I checked 2, 8, 32 and 64 units on macOS and Linux ARM64. Each of the 212 steps had a distinct writable report path within its project.
This checked paths only. The next trials used macOS ARM64, Rust 1.100.0 and cargo-nextest 0.9.152.

1. Give each of two libraries a test called `check`. Assert that two plus two equals four.
   Generate both lock files. Install the fast tools. Save each previous report before the next check.
2. Run `harness verify fast --all-units --step test-app000 --step test-app001` for packages named `app000` and `app001`.
   Change four to three in one package. Repeat, repair and exchange the packages.
3. Compare the command exit, each step and both test IDs in the XML. Repeat with a shared `CARGO_TARGET_DIR`.
   Both arrangements caught both faults on the first attempt and on retry. Both passed after repair.
4. Repeat with a cached build. Give the faulty source an earlier modification time than the build.
   Both faults passed with fresh XML. A new target folder exposed both faults in this fixture.
   A [separate build folder](#can-an-excluded-package-break-a-workspace) can also retain an old build.

**Direct checks.** I used the installed command with `targets=with-lib` and fresh folders for each case.
The gate step had `--config-file ../../.config/nextest.toml`. I tested both units in each shell.

| Input | Exit | Matching reports |
| --- | ---: | ---: |
| Valid source, no explicit path | 0 | 0/4 |
| Fault, step path | 100 | 4/4 |
| Repair, step path | 0 | 4/4 |
| Repair, nonexistent path | 96 | 0/4 |

The fault and repair checks each took under one second. A failed nextest command stopped the later checks.
The repairs ran Clippy and the documentation test command. These two packages had no examples.
I repeated the fault and repair with a library that had one example.
I used automatic configuration at the project root and an explicit path with a space in a nested project.
Both shells detected the fault in each layout. All four repairs passed with one example and one unit test each.

The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_cargo_paths.py) also found a missing instruction to confirm each package after a shared change.
The revised map restores that instruction. One reader asked which target folder held the XML.
After clarification, the reader identified the unit folder. This trial covers local builds only.

The quick check uses a substitute in `apps/shop`. It reads the configuration from a relative path with a space.
It checks the selected bytes and the instructions to enter each unit. Use the direct checks above for real reports.

#### Can two projects run the same binary with separate reports?

Yes. Use private target and build folders for a disputed result.
In the same macOS environment, I ran the pinned nextest tool directly in two project folders.
I used the following procedure with the standard nextest settings from `8a7b5e6`.

1. Give each library the package name `same`, version `0.1.0`, edition 2021 and one test called `check`.
   Use no dependencies. Generate each lock file.
2. In each test, write a different literal to `observed` before the assertion.
   Include the project letter and attempt number in the literal. Save earlier markers and reports elsewhere.
3. In one project, assert that two plus two equals four. In the other, expect three.
   Write both source files before starting either build. Keep their new modification times.
4. Set `tools` to the absolute folder with the pinned cargo-nextest executable. Start both copies together.
   Run `"$tools/cargo-nextest" nextest run --locked --profile default --retries 0 --no-tests=fail --workspace`.
   Give each project its own report path. Compare the marker, exit code and XML for each copy.
5. Exchange the expectations on each attempt. Use six pairs per arrangement and new folders between arrangements.
   Set `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` as shown. In the unset case, set only the target.

| Target | Build | Wrong marker | False pass | False failure |
| --- | --- | ---: | ---: | ---: |
| Shared | Shared | 6/12 | 4 | 2 |
| Private | Shared | 6/12 | 3 | 3 |
| Shared | Unset | 6/12 | 4 | 2 |
| Shared | Private | 0/12 | 0 | 0 |
| Private | Private, two series | 0/24 | 0 | 0 |

All 72 reports matched their process exit and named the expected test. The markers identified 18 runs of the other project's code.
These counts depend on timing. The trial used different source trees with the same package identity.
It cannot establish that sharing the target is safe for other builds. I ran two further local comparisons with the same markers, six pairs per case and the same tool versions.

- **Selected gate.** I copied the two-unit project twice without its outputs. I changed the test in `app000` in each copy.
  I ran `harness verify fast --all-units --step test-app000` with a shared `CARGO_TARGET_DIR` and no separate build setting.
  The gate, XML and exit agreed in all 12 runs. The wrong binary caused two false passes and four false failures.
  With separate targets, all 12 runs gave the expected result.
- **Excluded libraries.** I excluded both copies of `same` in the parent workspace.
  I set `manifest` to each library's absolute manifest path and ran `cargo test --offline --locked --manifest-path "$manifest"`.
  With both folders shared, the wrong binary caused four false passes and two false failures.
  With private target and build folders, all 12 runs gave the expected result.

I repeated only the excluded-library comparison in a Linux ARM64 container with Rust 1.100.1.
Shared folders gave three false passes and three false failures in 12 runs. All 12 private runs were correct.
These copies had no Git metadata. The results do not cover remote workers or Windows.

### Can a retry use another attempt's report?

Yes. Use [one empty report folder per attempt and group](../../../template/.agents/skills/ship-a-change/SKILL.md#check-test-reports).
Check the resolved path. The same absolute path can serve several checkouts.
Keep the earlier failure. Compare the process exit, the gate and each expected test ID.

I used the runner from `90b242c` with the generic `junit` parser.
Use the [interruption probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_interruption.py) from this revision. The earlier probe lacks `--junit`.
Build the debug runner with `(cd runner && cargo build --locked --offline)` after caching the locked sources.
Run these commands separately on macOS or Linux.

```sh
python3 -B tools/probe_interruption.py --junit
python3 -B tools/probe_interruption.py --junit --isolate
```

The probe stops its own verifier after the worker saves a passing report for `Order.price`.
The retry writes a failing report for that ID. It saves a copy before signaling the waiting worker.
The worker then writes the old report to the original path. The exporter exits zero in both cases.
The probe compares the reports with the command status, gate row and step record.
The wrapper prints `exported` only after a successful export. The probe checks this marker for each retry and repair.
A test failure in XML can mask an exporter error in the [findings](../../../runner/src/parsers/generic.rs).
It moves the reports aside before checking the repair.

| Probe | Direct and workspace rows | Exit | Faults detected |
| --- | --- | ---: | ---: |
| Shared path | `STALE REPAIRED` | 1 | 0/12 |
| Separate path | `DETECTED REPAIRED` | 0 | 12/12 |

Exit 2 means the trial cannot establish the result. Six separate changes produced exit 2.
I omitted the repair write, changed the expected test name, emptied the saved copy or suppressed the late write.
I also removed the final signal in one copy and made the exporter exit 7 in another.
The workers used named pipes to order the writes.
Each command took 0.66 to 0.77 seconds on macOS and 0.16 to 0.23 seconds in a Linux container.
I ran each command three times per system. Both systems used ARM64 and Rust 1.100.0.
These were selected steps. They cannot establish a full tier result.

#### Other reports from pytest

I used pytest 9.2.0 with CPython 3.12.12 on macOS and 3.11.2 on Linux.
I generated reports for a tax and a total. A shell step copied a selected report or wrote nothing.
I ran 11 steps three times on each system. Each row below summarizes six results unless stated otherwise.

- Both valid tests passed before and after repair. A failed total gave FAIL.
- With no new report, the gate repeated the earlier PASS or FAIL. After archiving the file, all 12 retries gave UNKNOWN.
  The [file time check](../../../runner/src/parsers/test.rs) allows two seconds for coarse clocks.
  The old files were under 0.1 seconds old at the end of these retries.
- Two copies of the tax test gave PASS with two examined. The total was absent.
  Running only the tax test or skipping the total gave PASS with one examined.
- A passing report with exit 7 gave FAIL. The wrapper must preserve the test command's exit status.

#### Two projects with the same test IDs

I ran two verifiers on the tax and total reports. Each project used its own checkout.
The earlier program waited. The second wrote and saved its report. The earlier program then wrote its report.
I compared each saved copy and both gate records with the original pytest results.
I exchanged the valid report and the failing report. I repeated each order three times per system.

| Output of both programs | False passes | False failures |
| --- | ---: | ---: |
| Same file through a relative path | 6/6 | 6/6 |
| Symbolic link to the report directory | 6/6 | 6/6 |
| Two hard links to one report | 6/6 | 6/6 |
| Separate files | 0/6 | 0/6 |

Both programs wrote in place and exited zero. All earlier programs received their own verdicts.
The table counts the second program. A hard link can share a file even if the absolute paths differ.

#### Can one unit inherit a different unit's pass?

Yes. I used the [unit fixture](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_units.py) with 64 units and two files per unit.
Each project ran `harness verify fast` once with a single report path. I ran four projects concurrently per system.
I used a new project for each case. Each unit logged its name and copied any report it found after its step.
I checked the name in the XML and the state and count in every step record.

- Control. All 512 units wrote their own result and passed.
- Missing output. Every eighth unit from the second onward exited zero without writing a report.
  All 64 omissions inherited a pass from another unit. The other 448 units passed with their own reports.
- Archive. Before each unit ran, the step moved any previous report aside.
  All 64 omissions gave UNKNOWN. The other 448 units passed with their own reports.

Archiving alone cannot stop a late writer. Keep separate paths when workers overlap.
These trials use local files and synthetic inputs. They do not measure other parsers or hosted report collection.
The runner change needs an owner decision. See [OQ-010](../../owner-queue.md).

### Can a complete test report hide an old worker?

Yes. At `8ffcea1`, both test IDs could pass with a broken build on disk.
The [delivery steps](../../../template/.agents/skills/ship-a-change/SKILL.md#check-restored-python-inputs) now require a fresh interpreter after installation.
Leave shared workers running. Repeat uncertain groups in private environments.

```sh
python3 -B tools/probe_gate_reports.py WorkerPool
```

The optional probe starts two Python workers. Each imports a module and waits for a signal.
In a mixed pair, replace the module after the first import and before the second.
Give one worker the price test and the other a positive value check. Then exchange assignments in a new pair.
The price test expects 12. The fault returns 13. Success means the probe saw the expected errors and the recovery.
The probe compares each process ID, loaded build, test ID and result.
I changed each field in a separate copy. All four copies failed the comparison.

Three runs passed on each system. Each Linux run took about 0.7 seconds.
The macOS runs included the delivery text checks and took 2.3 to 3.7 seconds.

#### Separate test with compiled code

I used the five ARM64 Python environments from the [cache comparison](#separate-evaluation) and pytest 9.2.0.
I built a C extension on macOS and a shared library for `ctypes` in the Linux container.
Each worker had a private environment and cache. The compiled code returned its build ID and a charge.
I compared the ID with the intended build and checked the file digest separately.
The tests in `test_price.py` were `test_charge` (expect 37) and `test_region` (expect a positive charge).
The fault returned 38. I ran both assignments three times per interpreter.

| Pair | Wrong verdicts | Workers with old code |
| --- | ---: | ---: |
| Both original | 0/30 | 0/60 |
| Original and broken | 15/30 false passes | 30/60 |
| Both broken | 0/30 | 0/60 |
| Broken and repaired | 15/30 false failures | 30/60 |
| Both repaired | 0/30 | 0/60 |

All 300 assigned test IDs had results. Only the worker with the exact charge test determined the verdict.
The equal split follows from exchanging assignments. It gives no estimate of the frequency in a team.

A new process ID alone also failed to identify the build.
[Python describes what a fork inherits](https://docs.python.org/3/library/multiprocessing.html#contexts-and-start-methods).
On Linux, I kept a library open in the parent and replaced the file before starting each pair.
In all six changes, both children saw the correct file digest. The forked child returned the old value.
The child started with `spawn` returned the current value. Both methods passed three unchanged controls.
These local trials exclude remote workers, Windows and actual team workloads.

### Can one inventory gap hide another?

**Yes.** At `559ec96`, the [separate Rust comparison](https://github.com/malivix/agent-harness-template/blob/719c3d4/runner/tests/provenance.rs)
checks tracked files before it checks rule headings, measures, steps, skills and agents.
The first failed assertion stops that test. The command and hook test also checks commands first.

Use the [optional comparison](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/acceptance.md#repeat-the-inventory-comparison) to see all missing names together.
The check reads Git objects directly. It compares unique names against a single read of the inventory.
It includes every tracked path, including product files. It accepts both step and check rows for a gate.
It uses the first word of a command or hook row. It does not interpret Rust code.
It cannot prove that a new source layout still exposes every name or that a proposed action has taken effect.

1. Run `python3 -B -m unittest tools.test_check_provenance tools.test_ci_checkouts`. Expect `OK`.
   The two readers share the same limit and timeout handling. The CI reader keeps its existing limits.
2. Run `GIT_DEFAULT_HASH=sha256 python3 -B -m unittest tools.test_check_provenance`. Expect `OK`.
   The test uses a new repository and the full object ID in each case.

On macOS and Linux ARM64 the first command ran 31 tests. The second ran 14.
The tests plant gaps in all eight groups and change a measure without changing any path.
They also cover a replacement commit, local edits, an unusual file name, an invalid action and an incomplete source.
The tool rejects an inventory above 4 MiB, total Git output above 8 MiB or a Git read above 15 seconds.
An incomplete comparison gives exit 2 without a partial report.
Tests cover nested TOML, invalid arrays, a long blank section and the digest of fixed bytes.
A separate trial changed the expected digest. The guide command stopped before Cargo started.

In five local runs on macOS with Python 3.14, the median for seven synthetic files was 0.127 seconds.
I added 50,000 paths to the Git index with one shared blob, then committed the tree.
The median was 0.173 seconds. All five runs reported `file 50007 observed, 50000 missing`.
This measures path count with a small set of standards. It excludes compilation, network access and human review.

**Proposed.** Test the following additional risks before using the harness with a large team.
The trials used disposable projects on one macOS host. The setup timing trials used release builds.
The other local runner trials used debug builds unless specified.
Each trial checks an observable outcome. Elapsed times depend on host load.

### Can a shorter guide lose an owner decision?

Yes. Use the [comparison](../../../tools/compare_standards.py) before accepting a shorter reference.
Review every reported authority change. The tool cannot decide who has authority.

**Size trial.** I removed prose outside the existing records from a disposable core installation at `7c3e2ce`.
I kept headings, tables, links and lines with inline code. The count fell from 39,501 to 37,483 words.
The fast gate and the old comparison passed. The edit lost the minimum tier for critical paths and the source order.
I rejected the edit. The current rules, table rows, owners, status lines and decision labels alone use 21,280 words.
I counted each source line once. Keeping all those lines unchanged cannot meet the 15,000-word target.

**Prediction.** Detect all nine edits below. Accept a blank line, a wrapped sentence and an unrelated prose edit.
The old comparison detected none. The new comparison detected all nine. Both accepted all three controls.
The fast gate passed all 12 cases. This optional comparison adds no gate.

| Location | Separate edits |
| --- | --- |
| [Agent conduct](../../../template/docs/standards/agent-conduct.md) | Give an agent the owner's right to change rules. |
| [Autonomy tiers](../../../template/docs/standards/agent-conduct.md#autonomy-tiers) | Lower T3 to T1. Ask again. Ask on every change. Ignore earlier decisions. Disable the sandbox. Remove approval of the head commit. |
| [Source order](../../../packs/standards/docs/README.md#source-order) | Exchange the first two sources. Decide a conflict alone. |

The tool compares the introduction under `# Agent conduct` and the sections under `## Autonomy tiers` and `## Source order`.
It stops each comparison at the next level one or two heading. It keeps list order and the indent of each list marker.
It matches repeated headings by title and occurrence. If you remove a duplicate, review all later occurrences of that title.
It ignores blank lines and fenced examples for this comparison. A simple line wrap between words can give the same result.
Other records, such as a complete rule, still use their original comparison.
The section titles must match. Review other headings, Markdown rendering and meaning separately.

**History trial.** I compared each of the last ten changes to the template standards at `7c3e2ce` with its parent.
The new tool retained all 458 earlier differences. It reported five additional sections in `9ec6e20`, `924c6d0` and `e114a13`.
For example, `924c6d0` changed how an agent handles commands without a matching rule.
The [lookup](../../../tools/read_standard.py) gave identical output with both parsers on each revision for TEST-04, QM-41, AGT-07, AGT-10 and STD-01.
These are changes in this template. The trial gives no evidence about team adoption.

**Repeat one case**

1. Follow the [copy procedure](#can-a-workspace-share-one-standards-folder) with two independent copies of the core standards.
2. In the second copy of `agent-conduct.md`, change only the minimum tier in the sentence about critical paths to T1.
3. Run `python3 -B tools/compare_standards.py "$before" "$after"`.
   Expect exit 1 and `changed authority  agent-conduct.md:10` for the template at `7c3e2ce`.
   A change points to the new heading. A removal points to the old heading.
4. Restore the sentence and repeat the command. Expect exit 0 and `0 removed, 0 changed, 0 added`.

### Can a workspace share one standards folder?

Keep independent copies. A child without its standards met the size limit but failed 18 link checks.
The [layout guide](../../../packs/docs/project/docs/layouts.md#inheritance) explains what the source labels mean.

I predicted that sharing the root folder would break local links or lose a local rule.
I used a core workspace and one child without Git. The control at `4cf2fce` had 39,633 words.
With the shorter guide, the child had 39,501 words. The 19 standards contained 28,841 words.
The size target remains open.

| Child folder | Source from `harness workspace list` | Result |
| --- | --- | --- |
| Complete independent copy | repo | Both the links check and the workspace gate passed. |
| Absent | root | 10,660 words. The gate reported 18 link failures. |
| Empty | repo | The gate reported 18 link failures. |
| Only a local README with a title | repo | The gate reported 16 link failures. |
| Symbolic link to the root standards | repo | The upgrade preview reported no change. The gate reported 18 link failures. |
| One hard link to the root test standard | repo | The gate passed even after an edit changed both copies. |

I expected one fewer finding with an empty folder. The links check still reported a missing path in `AGENTS.md`.
After removal of the child standards, the upgrade preview listed 19 additions.
Two upgrades restored and retained the original files. Two further upgrades preserved a local rule in a separate file copy.
The layout guide also survived two upgrades with and without Git. An edited guide kept its text and gained a `.harness-new` copy.

**Root scope.** I added a broken link to `docs/standards/testing.md` at a workspace root with 16 children.
The default fast run selected none. With `--all-repos`, all 16 passed.
Only `harness check links` at the root reported the missing target.
In one child the same change failed the workspace run and its retry.
The default `link_scope` excludes `docs/layouts.md`. A broken link there passed even the direct check. (Fixed by [R-352](../../rulings.md): the default now holds `docs/*.md`.)

**Compare two copies**

1. Save a separate copy of the standards before the edit. Keep both folders unchanged during comparison.
2. Run `python3 -B tools/compare_standards.py "$before" "$after"` from the template checkout.
   Expect `0 removed, 0 changed, 0 added` for identical records. Exit 1 indicates differences.
   Exit 2 indicates invalid input. Examine the paths. Use local folders without symbolic links.
3. Run `python3 -B -m unittest tools.test_compare_standards`. Expect `OK`.
   The [tests](../../../tools/test_compare_standards.py) include a renamed hard link and an independent file with identical text.

The old comparison gave exit 0 after a shared edit. The new comparison rejects a Markdown file that shares its identity with any file in the other folder.
This includes an upgrade copy with the suffix `.harness-new`.
The tool compares at most 128 identities at a time. Each batch requires another scan of the opposite folder.
It examines the named folders and their contents. It does not inspect ancestor links or detect concurrent changes.
A separate copy made after the shared edit still gave exit 0. Only the earlier copy exposed the added rule.
Review [meaning and exceptions](../../research/measurement/2026-12-12-reference-integrity.md#what-the-comparison-can-miss) separately.

### Can an excerpt lose an exception?

Yes. The [offline lookup](../../guide/README.md#find-a-rule-or-measure-offline) at `df9832b` found `QM-61`.
It omitted the exception for unpublished packages. For Rust, `QM-181` omitted the exemption for crates with `wire = true`.
The original command asked readers to open the source. It still takes a separate review to apply a rule.

**Repeat on macOS ARM64 with Python 3.14.7.**

1. Use the same release runner to install `core` and `core,rust,go,python,typescript` in separate disposable folders.
2. Run the earlier and current tools on each ID separately. Keep both versions of `compare_standards.py` with their lookup tools.
   Use the relative path `docs/standards`. Count words at whitespace in the complete output.
3. For the all-pack copy, check the exception for `QM-61`. Check the details in the Rust lists for `QM-170` to `QM-173`
   and `QM-177` to `QM-181`. Include the trait exemption and the `wire` condition.
4. Copy the all-pack standards to an independent folder. Use `python3 -B tools/compare_standards.py --all BEFORE AFTER`.
   Confirm exit 0. Change one note at a time. Compare and restore after each change. Keep the table rows and inline code.
5. In the core quality measures, replace “except for” with “including” on line 301.
   In the Rust supplement, reverse the trait exception on line 109.
   On lines 111 to 114, change unused to mandatory, without to with, non-test to test and exempt to required.
   On lines 128 to 132, reverse the conditions for the allow lists, same-file calls and the `wire` flag.

| Installation | IDs found by both | Median words before | Median words now | Longer reports |
| --- | ---: | ---: | ---: | ---: |
| Core | 313 | 75 | 85 | 106 |
| All packs | 407 | 86 | 103 | 132 |

Each earlier output line still occurred in the corresponding report. The ten selected details appeared only in the new reports.
The core guide example grew from 156 to 267 words. In seven runs per version the median changed from 52.9 to 54.9 ms.
The earlier comparison flagged one edit on a line with a proposal label. The new comparison flagged all eleven.
Both comparisons accepted the original and restored files. A `changed notes` location identifies the first note in the section.
Read the whole section to find the edit. The comparison can flag a change to formatting alone.

Run `python3 -B -m unittest tools.test_read_standard tools.test_compare_standards`.
The tests also move a retirement between repeated headings. Retired rows alone cannot supply the comparison baseline.
In review, swapping the notes on identical active and retired rows passed the first comparison.
A paragraph break also changed the visible text without a finding.
Keep each occurrence, the complete row, its retirement status and the note boundaries in the comparison.
A `Status: Retired` or `Status: **Retired**` declaration covers its heading and descendants.
Use the template format. Check other headings, tables, links and exceptions outside the section separately.
These trials measure retrieval and change detection. They do not measure agent speed or team performance.

### Can an agent find a local rule offline?

Use the [lookup procedure](../../guide/README.md#find-a-rule-or-measure-offline) when the ID is known.
The tool recognizes a level-three ID heading with a rule directly below it.
It uses the five or seven standard columns for a measure.
It treats the template's retirement, exclusion, proposal and pack lists as references.
Check renamed sections and nonstandard Markdown separately.
It includes related rows with IDs, lists or ranges in the first cell. This earlier trial omitted references in prose.

1. Install `core` in a disposable folder. Repeat with `core,rust,go,python,typescript`.
2. List the rule headings and the measure rows. Compare each location and text with the output for all IDs.
   The core returned 191 rules and 122 measures. All packs together returned 233 rules and 174 measures.
3. Run the guide example seven times. Count words at whitespace. The core returned 156 words with a median time of 46 ms.
   The two source files had 9,158 words. With all packs, `TEST-02 TEST-15 QM-05` returned 382 words from four files with 11,925 words.
4. Edit the `TEST-02` title. Upgrade from a template copy with a different change to that title.
   Both projects returned the local title. The new title appeared only in the `.harness-new` copy.
5. Remove the local rule heading. Expect ``no definition for `TEST-02` (lookup-missing)`` and exit 1, even with the Rust supplement.

These counts measure output size on macOS. They cannot establish reading cost or decision quality.
The installed core had 39,516 words in this earlier trial.

### Can a new user build the runner?

**Exploration.** The first command in the old guide cloned the template.
The next command ran Cargo outside the clone. The default compiler was Rust 1.97 nightly.
Cargo returned 101 because the runner requires Rust 1.100.0. Starting Cargo in `runner/` selected that version.
In a shell trial, a failed clone or build could still lead to a successful `harness doctor` from an earlier installation.

**Prediction for the repeat check.** Use two copies of the setup example, one from each guide.
Test a failed clone, failed build, failed doctor check and a successful run.
Reject the change if either example continues after a failure or reports the wrong exit code.
Check the commands in both `sh` and `bash`. Include a space in the home folder name.

**Result.** I put three small programs first on PATH in a temporary folder.
Each recorded its call. The Git substitute created the destination folder even on failure.
Each program returned 1 for its selected failure and 0 otherwise.
I compared the examples from `25eea1a` with the two examples at `b62b9a1`.
In both shells, both old examples returned 0 after a clone or build failure.
The new examples stopped at the failed command. The successful cases ran all three commands.
After the trial, the [guide](../../guide/README.md) linked to the [README](../../../README.md) to keep one example.

I put a different program called `harness` first on PATH. It returned 0.
At `bb54562`, the README example ran this program before the path check.
The final example prints the path first. Compare it with the path from Cargo before running the binary.
I tested the revised block in both shells with a failed clone, failed build, missing program, wrong path and correct path.
All ten cases stopped or printed the expected path. Neither shell ran the substitute.
The protected agent instructions still use the old build command. See [OQ-004](../../owner-queue.md).

I also installed the core from `25eea1a` into two folders. I edited one copy of the installation runbook.
The upgrade preview reported `update` for the original and `skip-edited` for the local copy. It changed neither file.
After two upgrades, the first folder had the new runbook. The second retained the local edit and the new `.harness-new` copy.
Both folders passed `harness verify fast`.

### Can installation succeed with a broken CI path?

Yes. At `9d3c5ec` on macOS, I used a new Git repository for each case.
I committed one marker and ran `harness init --from "$template" --name sample --owner example --yes`.
I compared the generated setup in `harness/project.toml` with both jobs in `.github/workflows/ci.yml`.
I ran only the first `cd` in Bash with these fixed names. I checked the result with `pwd -P`.

| Marker path | Init exit | Both jobs used the same setup | Folder change |
| --- | --- | --- | --- |
| `package.json` | 0 | Yes | Correct |
| `apps/web/package.json` | 0 | Yes | Correct |
| `web apps/cart/package.json` | 0 | Yes | Exit 1 |
| `api service/orders/requirements.txt` | 0 | Yes | Exit 1 |
| `apps/web ui/package.json` | 3 | No workflow checked | Invalid step ID |

The [pack merge](../../../runner/src/pack/merge.rs) uses [literal replacement](../../../runner/src/pack/render.rs).
In the two failed folder changes, the parent contains a space. The generated step ID uses only the last folder name.
[OQ-007](../../owner-queue.md) covers the protected repair. The [optional check](../../guide/README.md#check-unit-paths-before-installation)
reports the problem before installation. It cannot repair an existing workflow.

**Scale.** For each size, create empty files `apps/cart-N/package.json`. Start N at 0.
Run the optional check. Rename `apps` to `web apps` and repeat.
With 1, 32, 128 and 512 units, the release build returned 0 for each control.
It returned 1 and counted every affected unit after each rename. At 512 units the two checks took 5.19 and 5.23 seconds.
The debug build reached the ten-second limit on both 512-unit cases. Keep that result incomplete.

**Pack controls.** I also ran the seven optional [pack cases](../../../runner/tests/packs_e2e.rs) at the same revision.
Each ran alone in its test process. All seven passed. The first failing fast report included the indicated step.
Times start at process launch. I polled for reports about every 90 ms. These are single local observations.

| Case | First fast exit 0 (s) | First fast exit 1 (s) | Failed step | Total (s) |
| --- | ---: | ---: | --- | ---: |
| JavaScript | 0.88 | 1.36 | `ts-test` | 5.31 |
| TypeScript | 6.95 | 8.39 | `ts-test` | 24.59 |
| Python | 4.93 | 5.52 | `py-test` | 6.29 |
| Python with dependencies | 6.13 | 6.71 | `py-types`, `py-test` | 11.82 |
| Go | 12.34 | 13.12 | `go-test` | 15.72 |
| Rust | 78.53 | 79.86 | `test` | 82.97 |
| Rust in a subfolder | 71.08 | 72.07 | `test-backend` | 75.27 |

Use the [pack procedure](../done/2026-12-12-pack-integration.md) with one exact test name per process.
I used Node 24.13.1, Go 1.24.4, uv 0.11.32 and Rust 1.100.0. Two non-Rust cases could run alongside one Rust case.
I used local caches and a fresh shared Cargo build folder for the two consecutive Rust cases.
I set `CARGO_PROFILE_RELEASE_OPT_LEVEL=0`, `CARGO_PROFILE_RELEASE_LTO=false` and `CARGO_BUILD_JOBS=6` for those cases.
The times exclude compilation of the test program. An exit of 0 can include skipped steps.
We still need default Rust installation times, hosted setup checks and a trial with an independent team.

### Can the checker compare one step at a time?

Use the runner to check each complete file first. For the generated layout, compare each step with the tool table.
Count every problem. Keep the first five positions per problem. Keep the input bytes for the final stability check.
If the layout changes, discard the partial result and read the complete file.
A runner rejection still appears in the report. An unreadable file cannot supply part of a count.

**Repeat on macOS ARM64 with Python 3.14.7.**

1. Use the four-language folders in the [preview trial](#can-a-preview-find-conflicts-before-installation).
   Generate the files with the release runner from `dab8b3f`. Confirm that all pins match.
2. Keep the bytes of this repository's `harness/tools.toml` in memory. It contains only `lychee`.
   Use the same files for the comparison at `dab8b3f` and the new comparison.
3. Collect garbage. Start `tracemalloc` before reading the gates bytes. Parse both inputs and compare the steps.
   At the base use `read_retained_tables` and `compare_steps`. Now use `inspect_settings`. Supply two successful runner results.
4. Record the peak before stopping the trace. Compare reference counts, totals and the first five positions per problem.
   Restore the complete tool table and check again. Confirm that the gate bytes did not change.

| Units | Gate bytes | Missing references | Earlier peak in bytes | New peak in bytes |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 162,847 | 168 | 1,245,255 | 180,941 |
| 256 | 648,559 | 672 | 4,934,183 | 666,717 |
| 400 | 1,012,843 | 1,050 | 7,701,977 | 1,031,066 |

All results matched. Three runs at 400 units gave the same peaks. These figures exclude the runner and installation.
The separate command trial found all 1,050 missing references before and after installation.
At 416 and 512 units both commands exited 2 at the 1 MiB limit. These layouts remain unverified.

**Check the fallback.** Run `python3 -B -m unittest tools.test_check_existing.RetainedSteps`.
The cases include a duplicate ID, a broken last step, a header inside a multiline argument and a late change in tier order.
In a copy I collected all steps in a list before the first comparison. The first six new tests missed the change.
The added test detected it. The comparison must check the first pin before it reaches the broken last step.
On 8,192 missing references the earlier comparison kept all 8,192 positions. The new comparison kept five.
In a separate local trial I varied headings, order, line endings, byte order marks, tool keys and syntax errors in 1,500 inputs.
I supplied success and rejection for each gates file. All 3,000 Python reports and exit codes matched the base.
This simulated the runner result. It cannot establish which inputs the runner accepts.

### Can a preview find conflicts before installation?

**Prediction.** Supply the missing settings from a temporary folder with the requested packs.
Keep each local file in full. Reject a missed reference, a false warning or a write to the project.
Compare exit codes and the complete settings report after removing the preview labels and the shared row count.
Check for differences in local tool rows separately. A difference alone must keep exit 0.

**Folder trial.** I used the runner from `79e3551` on macOS ARM64 with Python 3.14.
Repeat the [guide command](../../guide/README.md#preview-a-folder-installation) with the release runner.

1. For each of core, Rust, Go, Python and TypeScript, run `init` in an empty folder.
   Use `--layout folder --vcs none --name sample --owner example --yes` with the template and pack.
2. Copy only `harness/gates.toml` from that folder to an empty project.
3. Preview each of the five packs in turn. Use a new copy for each pack.
4. Check that the retained file has the same bytes and remains the only settings file.
5. Install the selected pack in the copy. Compare all three files with the retained file and the two expected defaults.
6. Run `--step-settings`. Compare its report with the prediction. Count missing references directly in the files.
7. Repeat with only `harness/tools.toml` in step 2.

I ran the 50 cases three times with three workers. The files, reports and exit codes matched in every case.
In each series, 24 installations had 80 missing references. The other 26 passed.
The median times per preview were 2.10, 1.76 and 1.68 seconds. The longest times were 14.06, 2.43 and 2.55 seconds.
The times include the runner commands. They exclude the installation and the check after installation.
The first and third series overlapped development. The third included marker detection. These times cannot establish a speed change.

**Existing code.** At `244bf30`, a preview with only the core tools file and `app.py` predicted three missing pins.
Installation with the Python pack produced four. The extra step was `fast` step 3.
Two folders with `requirements.txt` and only one with Python code gave seven missing pins. The preview predicted three.
The exit code was 1 in every case. The step positions and totals exposed both errors.

The corrected preview uses empty markers and records which Python units contain code.
I repeated the comparison in 12 layouts. These included nested projects, caches, a virtual environment and two units.
The 12 reports matched. A second trial found two differences in four layouts on a case-insensitive volume.
The preview changed `SETUP.PY` to `setup.py`. The first spelling selects the pack without matching the `*.py` glob.
After the preview kept the spelling, all four reports matched.

**Excluded code.** At `f919864`, a copied `setup.py` from a cache or nested project could add a step.
I tested four layouts. Three had a Python marker above the excluded file. Each preview reported four missing references instead of three.
The fourth selected the pack inside the folder with the cache tag. It needed the step.
After the correction, all four reports matched. The preview keeps a `.py` marker only for a unit with Python code.
A separate scan trial used a test limit of seven entries and 5,000 files below four folders.
I counted entries read by the Python source scan. It stopped at entry eight after the correction. It had read all 5,004.

**Mixed projects.** At `af795b9`, I created folders `units/team-0000`, `units/team-0001` and so on.
I cycled through empty `requirements.txt`, `go.mod`, `package.json` and `Cargo.toml` files, one per folder.
Starting at zero, I added `main.py` to every eighth folder. I retained only the core tools file.
I selected `python,go,typescript,rust` and repeated steps 3 to 6 above.

At 4, 16, 64, 128 and 256 units, the reports matched. They counted 11, 42, 168, 336 and 672 missing references.
At 512 units, the preview reached the 10-second limit during concurrent builds. Installation completed separately.
The generated gates file had 1,296,175 bytes. The local check stopped at the 1 MiB file limit.
I counted 1,344 missing references directly in the files. Exit 2 leaves this layout unverified.

When I repeated the 512-unit trial, the preview stopped at the file limit in 4.34 seconds.
At 400 units, the file had 1,012,843 bytes. The preview counted all 1,050 missing references.
At 416 units, the file had 1,053,319 bytes. Both checks stopped at the file limit.
These results apply to this mix of steps and folder names. They cannot establish a general limit on units.

**Upgrade trial.** With the runner from `79e3551`, I added a local tool row to a core project.
For Rust, Go and Python I used `cargo-nextest`, `gotestsum` and `ruff`, respectively.
I used four copies per tool. The first row matched the pack. In the others I changed one field each.
I set `version` to `0.0.1`, set `source` to `https://example.invalid/tools/sample` or set `ci_only` to true.
I previewed each pack, ran `upgrade --packs` in the copy and repeated the preview and `upgrade --check`.

All 12 upgrades kept the local row. All 12 upgrade checks returned 0.
The previews identified the nine changed fields before and after the upgrade. The three matching rows produced no warning.
The six version and source changes passed the step check. A source text difference does not establish a different binary.
After upgrade, new steps used the local tools. The three CI-only conflicts then gave exit 1.

The [tests](../../../tools/test_check_existing.py) also use explicit defaults for the package, version arguments and CI setting.
The first comparison reported three differences. Applying the [runner defaults](../../../runner/src/config/tools.rs) removed them.
Another test gave the checker an unfamiliar field. It printed the field name. The corrected check gives exit 2 without the name.

These cases test settings in disposable folders. They do not measure conflict rates on teams.
I did not install the tools or run the project steps in these trials. A preview cannot prevent an installation write.

### Can valid files disagree about a tool?

**Prediction.** The current check accepts a missing tool row and a local step that requires a CI-only tool.
The extended check must identify both before installation. It must keep the matching pin and deferred step valid.
Compare all three tiers. Check two reference snapshots, then try different faults in fresh projects.
Reject a missed fault, a false warning on a valid control, a change to the input or a disclosure of a private value.

**Result at `6eb09d3`.** Yes. The original check returned 0 for a step without a matching tool row.
In a disposable core project, I ran `harness verify fast --step sample`.
The [pin check](../../../runner/src/commands/verify/pins.rs) returned 3 for the missing row.
With a matching row and no installed tool, it returned 4. A valid row cannot establish that the tool is installed.

**Repeat the comparison.** Use the [guide](../../guide/README.md#check-existing-settings-before-installation) with Python 3.11 or later.
Use this revision's script and the same runner for both commands. The earlier script lacks `--step-settings`.

1. In a disposable project, run `harness init --from "$template" --name sample --owner example --packs core --vcs none --layout folder --yes`.
2. Run the guide command with and without `--step-settings`. Expect exit 0 from both.
3. In the copy, change `[tool.lychee]` to `[tool.spare]` in `harness/tools.toml`. Leave the step unchanged.
4. Repeat both commands. Expect exit 0 without the option and exit 1 with it.
   Expect this line.

```text
tier `scheduled` step `1` (settings-pin)
```

5. Restore the original key. Expect exit 0 from both commands.

I tried core, Rust, Python, TypeScript, Go and an automatically detected monorepo with all four languages.
In each project I renamed the key for the last step that specified a tool, in fast, full and scheduled order.
The six controls contained 26 tool references. Both modes accepted each control.
The extended check found all six changes. The basic check missed all six.
I confirmed all six repairs with the extended check. These trials used generated settings without installing tools.

The [tests](../../../tools/test_check_existing.py) also cover a tool marked `ci_only` with a step that lacks `defer_to_ci`.
The [step rules](../../../packs/standards/docs/harness.md#5-harnessgatestoml) require deferral.
I changed a temporary checker to flag only an explicit false value. The original cases missed the change.
The new case omits the field and verifies the repair. It caught the change.
All 34 tests passed on macOS and Linux ARM64. The marker for a project command stayed absent.

**Earlier Python versions.** During review, Python 3.8 failed to load a type annotation before it read the arguments.
After the correction, the 11 basic cases passed on Python 3.8, 3.9 and 3.10 on macOS.
On each version, `--step-settings` returned 2 and specified the minimum Python version.

**One retained file.** For each language, I copied only the generated gates file into an empty project and installed core.
Then I tried the reverse in another folder. I kept only the core tools file and installed the language pack.
All eight checks before installation reported the unavailable comparison.
All eight installations kept the retained bytes. All eight `upgrade --check` commands returned 0.

After installation, the extended check found four missing references per Rust project and three per Go or Python project.
Both TypeScript projects passed. Adding the corresponding pack with `upgrade --packs` resolved the six conflicts in these copies.
I checked the references again. I did not test the installed programs.

**Existing projects.** I repeated the [20-snapshot trial](#can-an-installation-fail-after-it-writes-the-lock).
The basic check identified 26 rejected files in 16 snapshots. The extended check kept each rejection.
It located 15 excessive timeouts and counted 25 unsupported top-level keys across those snapshots.
These counts include repeated settings from the same history. They cannot establish 40 independent faults.
The last snapshot had two excessive timeouts and two unsupported keys. The first runner errors identified one location per file.
All 60 files retained their original bytes. I changed no timeout, tool or owner setting in the source.

**Cost.** I used three workers on macOS ARM64 with Python 3.14 and the debug runner.
I alternated the order of the two commands. I ran two comparisons, one before review and one after the corrections.
The median times per snapshot were 1.19 and 1.26 seconds for the basic check.
They were 1.16 and 1.27 seconds for the extended check. These results cannot establish a speed difference.
In a separate project, 4,096 scheduled steps named the same tool. I renamed the key and restored it.
The report counted all 4,096 conflicts and gave five positions.
The three checks took 4.13 to 4.17 seconds each with the debug runner.
With the release runner, the two series took 1.65 to 1.76 seconds per check.

The optional check cannot prevent an installation write or replace a tool test.
The [owner queue](../../owner-queue.md) tracks the installation change under OQ-006.

### Can an installation fail after it writes the lock?

Yes. At `2041cd1`, [init](../../../runner/src/commands/init.rs) writes the lock before it reads the tool settings.
The [initial check](../../../runner/src/sync.rs) reads the project and policy files and selected agent settings.
It does not check the three files in the [installation trial](../../guide/README.md#check-existing-settings-before-installation).

I used a local copy of the original source at `51e408a` and a later copy after 235 first-parent commits.
I used separate Git clones and selected the Rust pack by detection. I ran no project build or installation of pinned tools.
The original had 647 tracked files. The later copy had 1,427.

- Both installations kept the three settings files and left 45 copies with the suffix `.harness-new`.
  Each changed eight tracked files. Both previews reported `up to date`. Both sync checks found four conflicts.
- The original installation returned 0. The later one returned 3 for an unsupported table in the tools file.
  It had already written the lock. The harness check also found a timeout of 4,500 seconds above the 3,600-second limit.

The [reference tests](../../../runner/NOTES.md) measure a different property.
All 34 passed at the original revision. The later copy failed six tests.
One concerned dependency rules, three concerned workflows and two concerned provenance.
Those failures alone cannot predict whether installation works.

**Settings replay.** I took the two endpoints and the 18 intermediate revisions that changed at least one of the three files.
I ran the optional check with three workers on macOS. I repeated the trial after a reporting change.
Both runs gave the same results. All 60 inputs kept their original bytes.

| Result | Snapshots |
| --- | ---: |
| All three files parsed | 4 |
| The runner rejected the tools file | 6 |
| The runner rejected the tools and gates files | 10 |

The repeat took 1.1 to 2.2 seconds per snapshot, excluding the build.
The snapshots come from one history. This trial gives no estimate of the failure rate in other projects.

**Single faults.** I tested each file separately in a new core project with Git and again without Git.
I ran the optional check before `init`. I continued in disposable folders to observe the later results.
The table gives exit codes. The two layouts agreed. All six installations wrote the lock.

| Fault | Optional check | `init` | `sync --check` | `check-harness` | `upgrade --check` | `verify fast --step agents-md` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Unsupported table in tools | 1 | 3 | 0 | 0 | 0 | 0 |
| Unknown key in quality | 1 | 0 | 0 | 0 | 0 | 3 |
| Excessive timeout in gates | 1 | 0 | 0 | 3 | 0 | 3 |

The focused verification needs no project tool. Its success cannot establish that tool settings are valid.

**Repeat the checks.** From this repository, build the debug runner and run the [trial tests](../../../tools/test_check_existing.py).

```sh
(cd runner && cargo build --locked --offline --bin harness --target-dir target) &&
    python3 -B -m unittest tools.test_check_existing
```

The tests expect the native build at `runner/target/debug/harness`. Check the path if you use a custom target.
The guide selects the installed runner by its absolute path. A test checks that this selection takes effect.
A test with 4,097 bytes of diagnostic output checks the 4,096-byte limit during execution.

Each file has a separate temporary project. The tool check uses `init`.
The gates check runs the built-in `check agents-md`. The quality check uses the core gates and a focused verification.
For each success, the same command must reject a malformed file at the expected path.
A silent command returned success before this control. A concurrent edit also left a success line before the final comparison.
The reader now checks the three inputs again before printing any results. It cannot detect an edit that changes back.

The optional check does not change `init`. See [OQ-006](../../owner-queue.md) for the proposed runner correction.

### Can an installation pass without its instructions?

Yes. Use the [core list](../../../packs/docs/project/docs/runbooks/install-harness.md#core-instructions) in the installation guide.
Each link lets the existing links check identify a missing file.

We compared the template at `c6b5c13` with the revised guide on macOS with the same debug runner.
We repeated the revised checks in a Linux ARM64 container on the same host.

1. Run `python3 -B tools/probe_local_checks.py` with the debug runner and cached Python tools.
   The recovery trial installs the core in a temporary folder. It checks the files and the two Claude links.
   It removes all 14 files together. Expect a finding for each path in the guide.
   The upgrade preview must list all 14 additions and leave the files absent.
   The upgrade must restore the source bytes. The links check must then pass.
2. The Git trial uses a separate installation. Run it alone with `python3 -B tools/probe_local_checks.py GuideExamples.test_git_staging`.
   It compares the Git listing with all 16 paths before staging, after staging and after deletion.
3. For the clone trial, build the debug runner. In a new temporary folder, run `git init -b main`.
   Set `T` to the absolute template checkout path. Add `$T/runner/target/debug` to the front of `PATH`.
   Use agent mode in this temporary repository so that `init` leaves the hook settings unchanged.
   Run `HARNESS_AGENT=1 harness init --from "$T" --packs core --name sample --owner example --layout repo --vcs git </dev/null`.
   Stage the installation and commit it. For each file in the list, use `git rm -- "$file"`.
   Run `harness check links`. Restore with `git restore --source=HEAD --staged --worktree -- "$file"`.
   Repeat `git rm -- "$file"` for all 14 paths without restoring them. Commit the deletions.
   Run `harness check links`, `harness check-harness` and `harness verify fast`.
   Run `git clone --no-local . ../copy` with a new destination. Check links in that copy.
4. In a new installation, keep the files on disk. Ignore the delivery skill and the four Claude rules before staging.
   Compare the Git listing in the guide with the findings in a new clone.

| Case | Original | Revised |
| --- | --- | --- |
| Separate omissions in a folder or after staging | 1/14 per layout | 14/14 per layout |
| All files absent from the folder, commit or clone | 0/14 per case | 14/14 per case |
| Each deletion before staging | Links found 0/14 | Links still found 0/14. The Git listing found all 14 and both Claude links. |

The old review skill linked to the reviewer. Removing both hid the only finding.
The revised checks failed on the incomplete folder and commit. Complete installations passed.
The comparison of the folder, Git repository and clone took 7.0 seconds on macOS and 1.8 seconds on Linux with the revision.
We also checked links before and after the group removal in all four layouts and in folders with each of the four language packs.
Each complete case passed. Each removal produced all 14 paths.

On macOS, we also removed each of the 54 Markdown files separately in a folder without Git.
The links check detected 37 omissions before the change and 50 after it. It retained every previous finding.
It missed the root and runbook index files and the product files for features and vision.

The Git listing also identified all 16 ignored paths when we tested each separately.
With five ignored files on disk, the fast gate and upgrade preview passed. The clone lacked all five.
The first probe missed an empty rule and an incorrect target for the skills link. The revised probe detected both.
The gate and preview can still pass with 14 empty files. Compare content with the source.
On macOS, a directory at `.claude/rules/docs.md` with a tracked text file passed both checks.
An absolute link to the right folder can point back to the original checkout after a clone.
The probe now checks the file type and the exact relative link text. It cannot show which instructions an agent loads.

On macOS, we edited the delivery skill and removed the other 13 files. We upgraded twice with and without Git.
We repeated both cases with a local edit to the installation guide.
All four cases kept the edits and restored the 13 files.
The old local guide missed a later deletion until we merged the links from the new copy.
The preview identified the deletion in both cases.

### Can an upgrade restore the wrong content?

Yes. The [upgrade preview](../../guide/README.md#7-upgrade-a-project) can report the same `add` action for a new path and a lost project file.
The runner supplies the template copy in both cases. It did not delete the original in this trial.

1. Run `python3 -B tools/probe_local_checks.py GuideExamples.test_staged_project_copy GuideExamples.test_staged_merged_file` with the debug runner.
   Expect `OK`. The trials stage a local change and remove the working copy.
   They check for `add` for the product vision and `update` for the missing Git ignore file.
   Each trial recovers the staged version, repeats the preview and compares the bytes after two upgrades.
   Both trials run `harness verify fast` inside the temporary project.
2. Run `python3 -B tools/probe_local_checks.py GuideExamples.test_literal_restore_leaves_the_other_edit_alone GuideExamples.test_recreated_file_survives_recovery`.
   Expect `OK`. An earlier command, `git restore` without literal paths, also changed `plan1.md` when we restored `plan[1].md`.
3. Run `python3 -B tools/probe_local_checks.py GuideExamples.test_upgrade_guide_commands`.
   Expect `OK`. The test checks the order and arguments of the Git commands in the guide.

We used the runner at `0d16c17` on macOS and repeated the comparison in a Linux ARM64 container on the same host.
We edited five files in temporary projects. We used the root README, the product vision and features,
the runbook index and the Claude rule for docs. We saved their digests and removed all five files.

| Case | Source for recovery | Matches after upgrade alone | Matches after recovery and upgrade |
| --- | --- | --- | --- |
| Folder without Git | Saved copies | 0/5 | 5/5 |
| Missing working copies | Git index | 0/5 | 5/5 |
| New edits staged before removal | Git index with the newer edits | 0/5 | 5/5 |
| Staged deletions | Verified prior commit | 0/5 | 5/5 |

The fast gate passed twice in every case. Both systems gave the same results.
The runner preserved existing edits. It could not recover an unstaged edit that we never saved elsewhere.
In a separate macOS control, a new rule absent from the old lock and history needed the template copy.
The preview listed the same path for a committed deletion. We recovered that copy from the preceding commit.
On macOS, we staged a project rule at the new path before its first commit. We removed its working copy.
The preview still listed `add`. It listed `update` for two absent files, `.gitignore` and `.gitattributes`.
Both upgrades preserved all three edits when we recovered them first. Without recovery the fast gate passed twice with all three edits missing.

We also removed the final 13 bytes from a recovered product vision file on macOS.
With and without Git, the preview reported `upgrade: up to date`. The fast gate passed twice.
Only the comparison with the saved project copy detected the loss. Both complete copies matched.

We also created a file between the Git listing and the copy. On each system, `git restore --worktree` replaced all ten new edits.
The [checkout-index command](https://git-scm.com/docs/git-checkout-index) returned 1 and preserved all ten.
Both commands restored ten absent files per system. Both tests used literal paths.
These ordered edits do not test simultaneous writes or changes to the index during recovery.

### Can the index change during recovery?

Yes. The [earlier example](https://github.com/malivix/agent-harness-template/blob/943b57a/docs/guide/README.md#recover-a-missing-working-copy-from-the-git-index) checked the path and the recovered content.
A second writer changed only the execute permission. The bytes still matched.
An entry from `git add -N` also passed the path check. Git copied zero bytes.
Check the [index entry and the copy](../../guide/README.md#recover-a-missing-working-copy-from-the-git-index) separately.

1. Run `python3 -B -m unittest tools.test_probe_local_checks.IndexRecoveryTest`. Expect ten tests and `OK`.
   The tests change the index between commands in temporary repositories. They also check the working file.
2. Run `python3 -B tools/probe_local_checks.py GuideExamples.test_upgrade_guide_commands`.
   Expect `OK` for the order and arguments of the six commands.
3. Run the two [upgrade examples](#can-an-upgrade-restore-the-wrong-content) with the debug runner.
   Expect `OK` after two upgrades of each file.

On one host, we tried 14 cases with each Git object format, SHA-1 and SHA-256.
We ran them on macOS with Git 2.56.1 and in a Linux ARM64 container with Git 2.39.5.
The first command for the object size used `git ls-files` with `%(objectsize)`. Git 2.39.5 rejected it.
The revised example uses `git cat-file -s` with the full object ID.
On macOS, the first check of the probe arguments failed on Python 3.9.6 because `zip` rejected `strict=True`.
After we compared the complete lists, all nine guide examples passed on Python 3.9.6 and 3.14.7.

| Expected result per format and system | Cases | Count |
| --- | --- | --- |
| Accept the verified copy | Regular file, executable, unrelated staged change, line ending conversion | 4/4 |
| Report intent to add | A path with no staged content | 1/1 |
| Report empty content | A staged file of zero bytes | 1/1 |
| Report a link | A symbolic link in the index | 1/1 |
| Report a conflict | Multiple stages for one path | 1/1 |
| Detect a changed index entry | Different content of the same length, changed execute permission | 2/2 |
| Reject the working file despite equal index entries | Link, changed execute permission, other content or mode copied before the index changed back | 4/4 |

The first probe rejected all four cases before copying but gave the same reason for all four.
For a zero size, the revised probe compares the results of two [experimental Git options](https://git-scm.com/docs/git-diff).
The options show or hide an entry from `git add -N`. If Git rejects either option, the probe fails.
The recovery procedure stops at zero bytes without these options.

The two index readings can agree after an intervening change. Compare the file type, execute permission and saved content.
The trials used a fixed order of edits. They do not establish safe recovery during simultaneous writes.
Keep a single writer for recovery.

### Can a project reach a useful check in five minutes?

I used two new home folders on one macOS host. Each started with empty Cargo, npm and uv caches.
The machine already had Git, rustup, the toolchains, Node 24.13.1, npm 11.8.0, Python and uv.
Each trial shared one runner build across three new Git projects. Some builds ran at the same time.
The first trial used `5bb9e34` and the corrected commands.
The second ran the README block from `b62b9a1` against `25eea1a`, before the change to the path check.
Cargo reported withdrawn versions in the lock files. I kept the pins and used six build jobs.

1. Clone the template. Install the runner. Run `harness doctor` outside a project.
2. Create a project on `main` with one function that adds two numbers. Test that one plus two gives three.
   Use a Rust 2024 library, a Python module with pytest or a TypeScript module with Node's test runner.
   For TypeScript, use a strict `tsconfig.json` and install TypeScript 5.6.3 locally with npm.
3. Commit the files. Run `harness init --from "$TEMPLATE" --name calc --owner @example` with the clone path in `TEMPLATE`.
   Compare the original files. The first experiment stopped on an addition to `.gitignore`.
   Both original files retained their text. The repeats checked the complete files with the expected additions.
4. Run `harness tools install --tier fast`. Run `harness verify fast`. Require a passing test row.
   For TypeScript, also require a passing `ts-types` row.
5. Change addition to subtraction. Require exit 1 and a failed test row.
   Restore the file. Repeat the check. Compare the project files again.

Times are in seconds. Each total adds the shared setup time to one project's time through its first passing check.
The first trial sums command times. The second also includes project file creation.
The shared setup took 27.93 and 31.75 seconds respectively. The last two columns give separate check times.

| Project | First total | Second total | Detect fault, second trial | After repair, second trial |
| --- | ---: | ---: | ---: | ---: |
| Rust | 217.51 | 176.15 | 1.06 | 1.16 |
| Python | 33.16 | 38.53 | 1.48 | 0.82 |
| TypeScript | 32.60 | 35.87 | 3.48 | 2.17 |

All six tests detected the fault and passed after the repair.
Installing cargo-nextest took 186.90 and 142.50 seconds. Host load and download times can vary.

In an additional TypeScript trial, I changed the declared return type to `string`.
The runtime test passed. The compiler check failed with `TS2322` in 2.54 seconds. The repair passed in 2.64 seconds.

History checks skipped because there was no merge base. Projects also skipped checks for absent tools or settings.
The Rust library had no documentation example. The fast installation deferred tools for other tiers.
These results cover small local projects. They exclude language installation, a full tool installation and CI.

### Can two runner test processes share a checkout?

**Open issue [OQ-003](../../owner-queue.md).** Use separate checkouts or run one suite at a time.
The verification lock does not cover an independent `cargo test`.
A different Cargo target folder alone cannot isolate [the test fixture](../../../runner/src/fixture.rs).
The helper uses the manifest directory and deletes the previous folder with the same test name.

At `dbb086f`, I ran `harness verify fast` from the root and `cargo test --locked --offline` from `runner/` at the same time.
The checkout had local guide edits. The gate recorded `clean: false`. No tracked runner files changed.
Both suites reported missing Git files. The `runner-test` step reported seven failed tests. The direct suite reported eleven.
The runner removed the first log during normal rotation. I read it before rotation.
The direct log remains in `.artifacts/short-comparison/overlap`.
The two suites passed when I ran them separately.

I repeated both commands in a clean local clone of the merge base `dc70659`.
I removed the clone’s remote to run the full fast list on the default branch. The commit check skipped without a merge base.
The first pair passed. The runner compiled dependencies before it ran the tests.
For the next pair, I started Cargo when the runner created its test output file.
The `runner-test` step reported 16 failed tests. The direct suite reported eight.
Both failed in `accepts_breaking_mark`. One process tried to remove the folder while Git initialized it.
The timing and failure counts can vary.

I kept the local records under `.artifacts/short-comparison/`.
Use `clean41/` for the first pair and `warm41/` for the second.
Each folder contains `gate.json`, `runner-test.stdout` and `direct`.

In a temporary copy, I started two processes. Each created a fixture and committed its own marker.
The first process waited for the second commit. Both then checked their own file and Git content.
Different names passed. The first process lost its marker in all five pairs that used the same name.
A private prototype reserved a new folder for each process and removed only that folder on exit.
All five pairs passed. This experiment covers one helper. Other fixed paths still need review.

### Repeat the collision without running the suites

Run `python3 -B tools/probe_fixtures.py` with rustc and Git on PATH.
The table gives the results for the original probe at `5bb9e34`.
The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_fixtures.py) compiles a private copy of the helper.
The first process checks its marker before and after the second process commits and exits.
The second process also checks its marker before it exits. No timing delay controls the order.
The probe must detect a planted file deletion before it runs five pairs with identical names.
A missing marker file, a missing Git HEAD file or a marker absent from the commit counts as loss.
Other Git errors invalidate the observation.

| Input | Observation | Exit |
| --- | --- | ---: |
| Current helper from `dbb086f` | Different names passed. Same names lost content in 5/5 pairs. | 1 |
| Private prototype | Different names passed. Same names lost content in 0/5 pairs. | 0 |
| No rustc on PATH | No valid evidence | 2 |

This diagnostic runs on request. The current helper still loses data.
An exit of 2 also covers an invalid control, a driver error or a timeout.

### Can a repair change the project name?

**Prediction.** A unique parent keeps the project name and the marker of each live fixture.
Check two fixtures with one name in one process. Check five pairs across processes.
Reject a repair if the project name or either marker changes. Discard the trial if a control fails.
Use a suffix on the project name as a counterexample.
Run the default suite and check independent paths with one process and five pairs each.
Keep changes to the runner in disposable copies for [OQ-003](../../owner-queue.md).

**Result.** Adding a suffix stopped the collision. It also changed the title in
[`AGENTS.md`](../../../runner/src/commands/init/tests.rs) and the [export file name](../../../runner/src/commands/upstream.rs).
A third failure came from running a Git test outside a repository. It passed after `git init`.

The new probe checks both project folder names. It reads both markers while both fixtures exist.
It then closes one fixture and checks the other marker. It repeats the check in reverse order.
The five pairs across processes check both names and Git content.
All five versions passed the different-name and deletion controls.

| Helper in a copy of `5bb9e34` | Original exit | New exit | Observation with the new probe |
| --- | ---: | ---: | --- |
| Original | 1 | 1 | Lost content in one process and in 5/5 pairs across processes |
| Add the process ID and a counter to the project name | 0 | 1 | Name changed |
| Use the process ID alone for the parent | 0 | 1 | Lost content in one process |
| Let the first fixture remove the second parent on exit | 0 | 1 | Lost content when the first fixture closed first |
| Reserve a new parent for each fixture | 0 | 0 | Names and content stayed intact |

**Review and repeat trial.** In three more copies, start with the last helper in the table.
Replace hyphens with underscores in the project name in one copy.
Add a suffix only in the child process in another. In the third, add it only in the parent process.
Run the probe from `706f196` and the revised probe against each copy.
The first revision returned 0 for each. The revised probe returned 1 for each.
It also checks its own result by changing `child-project` to `child_project` in a separate control.
If the probe misses the change, it returns 2.

### Can other test folders collide?

Use a disposable Git checkout. Run `cargo test --locked --offline --no-run --message-format json` in `runner/`.
Find each test executable in the output. Run it with `--exact` and the full test name.
Add `--ignored` for the one hook test below. Check that one test ran and passed.
Then start two copies together. Wait for both. Repeat five times per test.
Count a pair as failed if either copy fails.

After the shared helper reserved a unique parent, all 13 tests passed alone.
These five tests still failed in all five pairs each. They used separate code to create their folders.

| Target | Test |
| --- | --- |
| `harness_runner` | `hash::tests::hashes_a_fixture_file` |
| `harness_runner` | `commands::tools_install::tests::a_matching_hash_keeps_the_file` |
| `workon_cli` | `tests::falls_back_to_local_default` |
| `ci_base` | `tests::not_a_pull_request_runs_branch_build` |
| `roundtrip_hook_files` | `tests::form_moves_to_the_main_checkout` |

These eight tests passed in all five pairs each.

| Target | Test |
| --- | --- |
| `harness_runner` | `checks::commits::tests::accepts_breaking_mark` |
| `harness_runner` | `config::tools::tests::absent_binary_is_none` |
| `harness_runner` | `config::tools::tests::version_on_stderr_is_read` |
| `harness_runner` | `config::tools::tests::version_args_reach_the_program` |
| `harness_runner` | `commands::tools_install::tests::a_recorded_binary_at_the_pin_is_installed` |
| `verify_runner` | `tests::exit_code_is_recorded` |
| `verify_runner` | `tests::environment_is_cleared` |
| `verify_runner` | `tests::tools_bin_is_first_on_path` |

The next private prototype also reserved separate folders for the other paths.
All 13 tests passed alone and all 65 pairs passed. Two overlapping default suites each passed 1,141 tests and ignored 41.
These local results do not cover every test schedule, forced exits or other operating systems.
The runner in this repository still needs separate checkouts or one suite at a time.

### Can a grade change sides?

**Yes.** At `b5d1805`, I exchanged the two groups of three fields in all 24 test rows.
I kept the header. The reviewer result changed from 13 hits and one alarm to 12 hits and no alarms.
The comparison changed in the opposite direction. These are artificial grades. This trial did not check the original grades.

For new trials, [match the two grade files by thread](../../research/measurement/2026-12-13-review-trial.md#score-a-new-trial-with-separate-grade-files).
Run `python3 -B -m unittest tools.test_score_reviews`. Expect `OK`.
The tests reverse the order of one grader's rows, then check both totals and the overlap.
Separate tests change the assignments, omit grades and submit one file twice.

On macOS, 500 generated tables gave the same totals with both commands and the previous counter.
Each trial used 16 faults and eight controls. Each grade file had a separate shuffle.
Swapping the two thread digests in one assignment after recording the digest caused 500 rejections.
These are checks of the calculation. They provide no additional reviewer observations.

I changed one operation at a time in 14 temporary copies.
The first tests missed three changes. Two ignored one grader for the reviewer prompt.
One returned an empty result from the original command. The new tests caught all 14.
Independent review found a missing check of the final newline and a test that failed on Python 3.9.
The revised tests caught an extra newline. All 20 passed on macOS with Python 3.9.6 and 3.14.7.
They also passed on Python 3.11.2 in an offline Linux container on the same host. Each suite took less than two seconds.

### Which historical failures can we use?

At `b5d1805`, 36 commits outside merges had a subject that started with `fix(`.
Of those, 22 changed at least two Rust paths under `runner/src` and added a `#[test]` line in the runner.
The source count excludes paths with a tests folder and files with the names tests.rs or fixture.rs. Inline tests can inflate the count.
It does not establish 22 independent defects.

I kept the original test in each of three private experiments. I tried both changes together, each alone and neither.
Each build used new target and build folders with Rust 1.100.0 on macOS.
The first test passed with one change. The second needed both changes to correct the same failure.
One partial repair in the third experiment fixed the target failure but failed a later assertion.
A narrower edit restored the intended failure in both incomplete cases that I repeated.
The initial comparisons used 12 builds. The repeat used two. Each took less than 15 seconds.

Exclude these development cases from the score. For each new case, record the expected failure and its cause before testing.
Compare the failing assertion and the observed result after each partial repair.
Reject a case if an unrelated failure supplies the only evidence. Keep the solutions and grades private.

### Can two reviews share a checkout?

**Prediction for GIT-09.** A separate folder for each review keeps both tasks and diffs intact.
Start the second review before the first sends its input. Repeat with a new head for the second review.
Reject a mix of inputs, a launch with an incomplete diff or old head, or a failure of the single review.

**Result.** With the [old commands](https://github.com/malivix/agent-harness-template/blob/a439d19/template/.agents/skills/review-change/SKILL.md),
the first review sent the second task in all ten pairs. Changing only the folder kept all ten pairs intact.
With the [new commands](../../../template/.agents/skills/review-change/SKILL.md), all 20 inputs matched.
The three replays took 3.00, 2.14 and 2.98 seconds in that order. Each included local setup.
The skill grew from 262 to 493 words. The commands add no hook or CI step.

Use a disposable local clone with the base and head commits. Use a separate shell for each review.
Use the default Git settings. Keep the captures outside the clone.

1. Select a pull request from the [sample](#which-commits-did-ci-test). Use its full base and head IDs.
   Check out the head in the clone. Run `mkdir -p .agents/agents`.
   Copy `template/.agents/agents/reviewer.md` to `.agents/agents/reviewer.md`.
2. In each shell, set `client=codex`. Use a function in place of Codex. Set `capture` to a different absolute file path in each shell.
   After you define the function, run `command -V codex`. Stop unless the shell selects the function.

   ```sh
   codex() { cat > "$capture"; }
   ```

3. Run the first shell example in the skill. For the old commands, replace `origin/main` with the base ID.
   Save `alpha`, a space, the base ID, a space, the head ID and a newline as the task file.
   This marker replaces the task only in the trial. Save a separate copy of the expected input outside the clone.
   Join the reviewer file, marker line and output of `git diff "$base...$head" --` in that order.
4. Repeat step 3 in the second shell with `beta`. Keep the expected files separate.
5. Start the second example in both shells. In each shell, run `cmp "$expected" "$capture"` with its own paths.
   With the old commands, expect a difference in the first task. The second matches.
   For the folder comparison, use the old commands with a new folder for each shell.
   Replace `mkdir -p .harness/out` with `review=$(mktemp -d "${TMPDIR:-/tmp}/review.XXXXXXXX")`.
   Use `"$review"` in place of `.harness/out` for all three files.
   For this comparison and the new commands, expect both comparisons to exit 0 without output.
   Use a single review as the control. Expect a match with all versions.
6. In a separate trial, use new capture paths. Advance the local head after preparation. Run the second example.
   Repeat with an unchanged head and only the first 20 bytes of the diff.
   The old commands send both inputs. With the new commands, expect a nonzero exit and no new capture each time.
   Repeat the new commands with `client=claude`. Expect no `Ready for Claude Code.` line in either case.

On macOS, the revised commands passed 13 Codex cases and 12 Claude Code cases in each shell (sh, Bash and Zsh).
The same cases passed in sh and Bash in an offline Linux container on the same host.
Both groups include missing and empty files and wrong commit inputs. Only the Codex group tests exit code 17.
For Claude Code, we tested the signal to start. We did not run either model.
With `diff.ignoreSubmodules=all`, the old commands showed one of two changes.
The first revision compared two incomplete diffs. The [Git option](https://git-scm.com/docs/git-diff)
`--ignore-submodules=none` restored the missing submodule ID change on both systems.

These trials test the commands only. They cannot establish review quality or protect files from another writer.
Comparisons can miss a change between reads. Keep the final comparison in the delivery procedure.

### Can two matching diffs omit a change?

**Yes.** At `4412676`, the [review commands](../../../template/.agents/skills/review-change/SKILL.md) accepted four incorrect or uncertain inputs.
The two commits had the expected IDs. The problem was the history that Git used to compare them.

| History | Result before the change | Expected result now |
| --- | --- | --- |
| Two branches merge each other independently | Git warned about two merge bases and selected one. The command returned 0. | Stop before review. |
| A shallow clone has both commits and one apparent merge base | The diff showed the change to `count`. It omitted the removal of `required` from `rule`. | Stop. Fetch one more level in this example. Show both changes. |
| A local replacement changes the head | The diff showed `local` in place of `published`. | Show `published`. Keep the local replacement intact. |
| A local graft changes the parent of the head | The diff omitted `count` and compared `rule` with the other branch. | Use the original parent. Keep the graft file intact. |
| Two branches diverge from one commit in a full clone | The diff showed the head change only. | Keep that result. |

Run `python3 -B -m unittest tools.test_probe_local_checks.ReviewHistoryTest`. Expect four passes.
The tests run the first shell example in temporary projects. The shallow clone uses a local file URL.
The head has two parents. One path reaches the base through two other commits.
The shorter path reaches an earlier version of the rule. At depth three, Git sees only the shorter path to a common ancestor.
After the fetch, the clone is still shallow. The base is now a visible ancestor of the head.

[Git can have several best common ancestors](https://git-scm.com/docs/git-merge-base).
In a [shallow repository](https://git-scm.com/docs/shallow), the history can end at an intermediate commit.
Use [`git diff --merge-base`](https://git-scm.com/docs/git-diff) with the two IDs.
Both tested Git versions rejected multiple merge bases with this command.
For a shallow clone, first require a visible path from the head to the base.
The separate review shell [ignores replacement objects](https://git-scm.com/docs/git-replace).
An independent reviewer found that this setting left a second mechanism active.
A graft file can give a commit different parents. The review shell now selects an absent graft file in its private folder.
Neither setting restores a working file. Verify the review inputs against the original commits.

I repeated the reviewer's case at `c761451`. I set `GIT_GRAFT_FILE` to a temporary file.
Its only line gave the head ID and the parent of the base, with one space between the IDs.
Both diff calls agreed on six files. With the new commands, both matched the four files in the original diff.
I repeated the comparison in sh, Bash and Zsh on macOS.

I repeated the four cases with SHA-1 and SHA-256 on macOS and Linux on one host.
Git 2.56.1 and 2.39.5 gave the same results. Six partial changes each failed at least one test.
One used the old three-dot comparison. Two permitted or rejected all shallow clones.
Two used replacements or grafts. One compared the tips directly.
A second reader asked whether two identical results could omit the same file.
At `3fab693`, I limited the diff to `rule`. The test for diverged branches passed with `count` missing.
It now requires both paths and their changes before and after the graft. The same omission failed the test.

All 20 inputs in the [paired replay](#can-two-reviews-share-a-checkout) still matched.
The replay used local substitutes for the review clients. It did not measure review quality.
The skill grew from 493 to 543 words. No hook or permission changed.

### Did the required status rule pass when the pull request merged?

**Question.** Can a configured rule and a successful upgrade check hide a bypass?
Compare each [pull request](https://docs.github.com/en/rest/pulls/pulls#get-a-pull-request)
with the [rule suite](https://docs.github.com/en/rest/repos/rule-suites) for its push.
Keep actor names, private links and job logs out of the report.

On 2026-12-13, five consecutive merges in one adopter repository shared one active status rule.
The previous merge commit was the next base in all four transitions.
The pilot used the [optional command](../../guide/README.md#inspect-a-merged-push) on macOS with Python 3.14.
The base template was `97e52e8`. The two earlier pushes served as controls.

| Pushes | Active status rule | Push | Required job |
| --- | --- | --- | --- |
| 2 | Pass | Pass | Check separately |
| 1 | Fail | Bypass | Failed before merge |
| 2 | Fail | Bypass | Failed after merge |

All three upgrade previews passed. A later job failure alone cannot show what GitHub did at merge time.
The rule record supplies that evidence. The result gives no reason for the exception.
The adopter used a different job name from the template.

**Try to attach the wrong evidence.** The live command matched all five results.
It rejected a sixth query with two different bypass records.
For an offline repeat, make five consecutive merges on one branch with one ruleset.
Give the first two a pass and the other three a bypass with a failed status rule.
Pair every pull request with every suite. Then set each push time to its paired merge time.

| Pairing | Correct pairs | Wrong pairs rejected |
| --- | ---: | ---: |
| Recorded times | 5/5 | 20/20 |
| Same second | 5/5 | 20/20 |

These replays used selected fields and synthetic responses. They test record matching on one chain.
The time check reflects the five observed pairs. It is no guarantee from GitHub.
Run `python3 -B -m unittest tools.test_probe_protection -k compare_status` for the offline cases.
The first version accepted zero commit IDs and records with errors. It also read a malformed suite number.
The revised tests reject all three.
Review exposed two more false passes. A repository name contradicted its full name.
An evaluation had no valid result. Both cases now give exit 2.

**Next.** Ask the owner to check bypass access. Observe an authorized trial with an unapproved protected edit.
Require evidence that GitHub stops the merge. Leave settings, permissions and the live project unchanged.

### Can a successful job establish the review settings?

No. Before a pilot, use the [settings report](../../guide/README.md#inspect-github-merge-settings).
Treat the result as an observation of the default branch. Keep the enforcement trial separate.

**Prediction.** At `5c96d51`, expect the status requirement and the review gap from [R-88](../../rulings.md).
Expect the report to reject an earlier commit. Never change a setting to test the report.

On 2026-12-13, two macOS runs on this repository gave exit 1 in 1.64 and 1.75 seconds.
Classic protection listed `required`. Code owner review and dismissal of stale reviews were absent.
Strict checks were off. The classic administrator flag was false.
The [active rules](https://api.github.com/repos/malivix/agent-harness-template/rules/branches/main) returned an empty list.
A separate read of [branch protection](https://api.github.com/repos/malivix/agent-harness-template/branches/main/protection) agreed.
The previous commit gave exit 2 in 0.48 seconds. The live results can change.

**Offline repeat.** Run `python3 -B -m unittest tools.test_probe_protection`.
The [tests](../../../tools/test_probe_protection.py) supply GitHub responses at the process boundary.
They cover two sources, a second page, incomplete reads and changes to either response.
The tool limits each CLI call to 10 seconds and 2 MiB of output.

In separate copies, I changed one condition at a time. Three of 27 changes escaped the first tests.
One used only the first check name. Two removed validation of the repository ID or context names.
I added cases for each. The repeat detected all 27 changes on macOS and Linux ARM64 on one host.
A substitute CLI also produced the expected results for both Git ID lengths.
Each length had a matching response, a review gap, excess output and a read failure.
The command kept the private text out of its output.

Review found that the first tests replaced the reader. They missed changes to both limits.
The first command also passed an unrelated environment marker to the child process.
The revised tests run the reader with a substitute executable.
They check the wait limit, the output limit and the command in the guide.
The substitute no longer receives the marker.

The live trial had no active ruleset. We still need an independent project with active rulesets and a protected change.
No forge setting, gate or agent permission changed.

### Which commits did CI test?

On 2026-12-13 I compared the ten most recent merges at `a439d19` with the [local records](#can-an-agent-compare-the-merged-files-with-the-preview).
These are changes to this project. The replay used distinct task markers for the same diff.
It gives no evidence that earlier reviews mixed inputs.

| PR runs | Seconds from completion of `required` to merge, in order |
| --- | --- |
| [38](https://github.com/malivix/agent-harness-template/actions/runs/49036983990), [39](https://github.com/malivix/agent-harness-template/actions/runs/49039582331), [40](https://github.com/malivix/agent-harness-template/actions/runs/49042548293), [41](https://github.com/malivix/agent-harness-template/actions/runs/49043150175), [42](https://github.com/malivix/agent-harness-template/actions/runs/49050934349) | 20, 25, 21, 18, 25 |
| [43](https://github.com/malivix/agent-harness-template/actions/runs/49051934457), [44](https://github.com/malivix/agent-harness-template/actions/runs/49053620460), [45](https://github.com/malivix/agent-harness-template/actions/runs/49059057993), [47](https://github.com/malivix/agent-harness-template/actions/runs/49061271782), [48](https://github.com/malivix/agent-harness-template/actions/runs/49062682872) | 17, 31, 34, 27, 17 |

All ten PR descriptions linked the correct run. Each saved record matched the job and squash.
For each run, both jobs (`fast` and `full`) logged the same checkout commit after `git log -1 --format=%H`.
The parents matched the base and head. The tree matched the preview and squash. Both jobs logged the expected merge base.
Each branch summary reported one or three skips. The counts alone cannot identify the steps.
For example, [PR 41](https://github.com/malivix/agent-harness-template/pull/41) reports local results but omits those CI skips.
The sample cannot establish complete reports or adoption by another team.

The [branch record](https://api.github.com/repos/malivix/agent-harness-template/branches/main/protection) listed `required` with `strict = false`.
It had no review requirement and did not enforce the rule for administrators.
The [active rules query](https://api.github.com/repos/malivix/agent-harness-template/rules/branches/main) returned an empty list.
These observations can change. They do not prove enforcement. See [R-88](../../rulings.md).

### Can a clean gate describe a temporary edit?

Yes. At `2b4ab6d`, the [runner](../../../runner/src/commands/verify.rs) checks the commit and Git status at the start and end.
The verifier lock coordinates verification runs. A different writer can edit a file between the two observations.
A clean result cannot establish which bytes a test read.

**Two writers.** In a temporary Git repository on macOS, I committed a file with one number.
The unit check required 7. It signaled a second process to write the temporary value.
The check read the number and saved it in an ignored file. It waited for the other process to restore the committed value.
It then tested the number it had read. The check used the same file without a pause in the private copy.
Each shared run recorded the correct head and `clean: true`.

| Committed | Read during the edit | Shared checkout | Private repeat |
| ---: | ---: | --- | --- |
| 8 | 7 | PASS | FAIL |
| 7 | 8 | FAIL | PASS |
| 7 | 7 | PASS | PASS |
| 8 | 8 | FAIL | FAIL |

I repeated all four cases with sh and zsh. The private checks agreed with the committed input in all eight runs.
A separate repeat in the original checkout after the writer stopped gave the same eight results.

**Repeat the installed procedure.** Build the debug runner. Run `python3 -B -m unittest tools.probe_gate_reports.IsolatedRepeat`.
The [tests](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_gate_reports.py) read the installed command.
One case uses a local build step that temporarily moves a file and restores it on exit.
Git sees no change before or after the check. The isolated run must detect the committed fault.
Another case advances the source branch. The repeat must still test the reviewed commit.

The first command accepted a different default branch tip, a missing branch, a symbolic head and a short ID.
The next version accepted shallow and unrelated histories.
I removed one protection at a time in private copies. The tests detected a missing base comparison,
a missing shallow check, a missing merge base check and selection of the latest branch tip.
The complete reporting trial passed 14 tests on macOS and Linux ARM64.

**Default branch.** The local [runner](../../../runner/src/commands/verify/default_branch.rs) uses the branch that Git names in `origin/HEAD`.
At `076ab34`, the private clone used the source checkout's change branch. Both checked commit IDs matched.
In the small test, a build ran for an unchanged folder. In the template repository, the commits step skipped for lack of a merge base.
The command now sets the reference in the private clone. The test checks both the reference and the build selection.

**Unit selection.** I repeated the two-unit test with 512 units of 32 files each on macOS.
The clone took 1.48 seconds. The selected step checked the changed unit in 0.84 seconds.
With `--all-units`, the same step ran all 512 units in 8.33 seconds and detected a planted fault in an unchanged unit.
Both gate records listed only `quick` in `steps`. Preserve the original options and compare unit rows.
These times measure one local run with small shell checks. They exclude fixture setup and cleanup.

**Staged changes.** A separate trial staged a file that makes the unit step fail.
The staged run failed. I then removed the working file and left the index unchanged.
The same command passed. The program read the working folder.
The repeat test now checks the difference with `git diff --quiet --`.
It verifies that restoring the file from the index exposes the fault again.
This comparison does not cover untracked inputs or changes during verification.
Keep staged, local, committed and CI results separate.

A preview and two upgrades kept the local skill edit in both Git and folder projects.
The new skill appeared in `.harness-new`. Without the local edit, both projects received the change directly.

**Limits.** Use the [repeat procedure](../../../template/.agents/skills/ship-a-change/SKILL.md#repeat-a-disputed-check) for disputed inputs.
Cloning copies history and can cost more than a focused test. It cannot stop a step from rewriting inputs in the copy.
Check required external inputs and build outputs separately. The trial does not measure frequency in a team.

### Can an installation change project permissions?

At `cd6ff17`, I installed Rust and TypeScript in a disposable copy of a project on macOS.
The owner requires separate decisions for changes to shared prompts.

| Trial | Ask entries retained | Deny entries retained | Exact ask and deny overlap |
| --- | ---: | ---: | ---: |
| Initial installation | 0/4 | 23/23 | 0 |
| Restored prompts in trial policy, two syncs | 4/4 | 23/23 | 2 |
| Upgrade from the same template | 4/4 | 23/23 | 2 |

The project hook stayed intact. The CI workflow still differed. No client ran.
A separate synthetic hook only printed an example. The [matcher](../../../runner/src/sync/hooks.rs) removed it.
See [OQ-011](../../owner-queue.md). The reader detects the change. The installer still makes it.

Build the debug runner. Run `python3 -B -m unittest tools.test_compare_permissions`.
Eleven cases passed on macOS and Linux ARM64. The [guide](../../guide/README.md#compare-project-permissions-before-adoption) explains the output.
The comparison covers shared Claude settings only. It cannot prove what a client permits.

### Can a short report name the omitted checks?

I compared the descriptions of pull requests 73 through 82 with the saved CI references and the local fast and full records.
I matched each final head before reading the records. Two sets of files also held results for older revisions.
All ten descriptions identified the reviewed head. Nine contained the saved CI run number.
None gave the local run folder names or listed each omitted step by ID. Some described the omissions in prose.
This comparison covers the descriptions only. It cannot establish what the author told the owner elsewhere.

The [reader](../../../tools/report_gate.py) reported all 28 SKIP and ten DEFER rows with their IDs and reasons.
The median output had 40 words. A fresh process took about 61 ms at the median on macOS, including startup.
I changed one field at a time in each record. The reader rejected all 100 copies.
I selected a step, used a Boolean exit code, removed the first row, changed the head or marked the tree dirty.

1. Build the runner as in the [delivery trial](#which-run-describes-the-commit).
2. Run `python3 -B -m unittest tools.test_report_gate`. Ten cases passed on macOS and Linux ARM64.
3. For a new sample, keep the command and its timestamped folder. Use the [guide](../../guide/README.md#report-one-git-check).
   Compare the printed counts, step IDs and reasons with the original rows. Keep failure details private.

Review found two valid records the first version refused. A monorepo test now names the failing `quick@web` step.
Two runs in one millisecond can have the same timestamp. The reader now accepts the numbered suffix.
Run the command from the project root so the expected commit comes from the right repository.

Only the original producer knows the complete command. A report-only invocation can leave an earlier file intact.
The reader checks internal consistency. A writer can replace both rows and totals.
The format mixes failure details with headers. A detail that resembles a row can prevent a report.
This sample comes from the template project. It gives no evidence about team adoption.

### Which run describes the commit?

Use the folder from the command output. A later successful run can cover a different checkout or one step.
The [runner](../../../runner/src/verify/render.rs) includes both PASS and REPORT in the printed pass count.

1. Build the runner with `(cd runner && cargo build --locked --offline)` after you cache the locked sources.
2. Run `python3 -B tools/probe_gate_reports.py`. Expect 18 tests and `OK`.
   The [trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_gate_reports.py) uses temporary projects and deletes them after the tests.

The installed skill test checks for the fields and row labels. It cannot assess the meaning of the text.
With the old template, 12 checks failed. The new template passed.
In the Git tests, `unit` and `style` each print `1 passed` when selected. Only `unit` has a PASS row.
Another configuration gives a PASS row with a finding. A `--report-only` command leaves the earlier gate intact.
The staged fault fails again after commit. A successful retry selects only `style`.
A local repair passes with `clean: false`. After commit, the repair passes with a new head.

At `a3a6af0`, I saved five command results on macOS, through the local repair. I replaced the temporary root with `/project`.
I gave each fresh reader the same results, the current head and one version of the delivery skill.
I asked for a short report for the owner. I set eight criteria before the first read.

- The first and final readers identified the failed unit and the local repair.
  Both named the skipped and deferred steps with reasons.
- The final reader also gave the run ID and command and distinguished the two older runs.
  I did not count the retry detail. The reader gave zero PASS rows and one REPORT but omitted the finding count for that run.
- Neither of these readers gave both the printed total and the PASS count for the last local run.
  The three intermediate readers gave eight, seven and seven details. The installation check found a broken link in the first draft.

In a separate Linux ARM64 trial, I used the [two builds](../../research/measurement/2026-12-13-ci-builds.md) at `a3a6af0`.
I ran `harness verify fast --ci --report-only` for a valid commit and an invalid summary.
Each run saved only the merge-base gate. The valid case returned 0.
The fault returned 1 while the branch printed `7 passed`. A separate reader reported the failed gate and seven REPORT rows.
This local simulation did not run on GitHub.

I changed one field or row at a time in ten local copies during the replay.
The first test version rejected a different head. The revision also rejected a Boolean exit code, a missing failure,
a missing pass, a hidden finding, a wrong clean flag, a wrong step, a wrong staged flag, a false total and an extra pass.
Review found two more omissions. The final replay rejected a missing skip reason and a missing failure explanation.
These cases test the replay itself. They do not authenticate a run.

The upgrade preview and two upgrades preserved a local edit with and without Git. The new skill appeared beside it in `.harness-new`.
Without the edit, both projects received the new instructions directly.
This trial cannot establish how often a team will omit a result or how well a reader handles missing CI records.

### Did the required job finish before the merge?

[PR 34](https://github.com/malivix/agent-harness-template/pull/34) changed head after the owner gave approval.
The final check found nine protected paths without approval of the new head.
The [later push to main](https://github.com/malivix/agent-harness-template/actions/runs/49032787260) passed.
That result cannot establish approval of the pull request.

| PR | Head | Run and attempt | Final result of `required` | Time relative to merge |
| --- | --- | --- | --- | --- |
| 33 | `b13d491` | [49028346747](https://github.com/malivix/agent-harness-template/actions/runs/49028346747) · 2 | Success | 6 s before |
| 34 | `acad092` | [49032600969](https://github.com/malivix/agent-harness-template/actions/runs/49032600969) · 1 | Failure | 71 s after |
| 35 | `0d48003` | [49032618850](https://github.com/malivix/agent-harness-template/actions/runs/49032618850) · 1 | Success | 104 s after |

1. Run `python3 -B -m unittest tools.test_probe_merge` for the offline cases. Expect `OK`.
2. Run `python3 -B tools/probe_merge.py 34 49032600969` from this checkout with GitHub CLI.
   Expect exit code 1 and this line for the recorded attempt.

   ```text
   PR 34, run 49032600969 attempt 1 failure, required failure, no matching PR link in the run, 71 s after merge
   ```

3. Use the other PR and run numbers to repeat the remaining observations. Compare the output with the table.

A rerun can change the attempt and result.

By default, the [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_merge.py) reads one run, its jobs and the pull request.
It compares the repository, branch, head, workflow, event and attempt. It compares the job completion time with the merge time.
All three runs matched the head and branch. All three returned an empty `pull_requests` list.
The probe reports the time difference but returns 1 for an absent link, late result, uncertain order or unsuccessful result.
For an open PR, supply `--reviewed BASE HEAD` with both full IDs from the independent review.

In this mode, exit code 0 covers only the selected evidence. The probe cannot verify the review, owner approval or which run is current.
It cannot identify how a merge occurred. The three reads can span a change.
Use the [delivery procedure](../../../template/.agents/skills/ship-a-change/SKILL.md) for a merge.
Test enforcement separately on an authorized project. On 2026-12-12, the [branch protection record](https://api.github.com/repos/malivix/agent-harness-template/branches/main/protection) had `enforce_admins.enabled = false`.
That observation covers this rule only. The live record can change and can require additional access.

### Can two pull requests use the same commits?

At `a4545c9`, the default comparison accepted six conflicting responses in an offline trial.
I kept both commit IDs. I changed one branch name or repository ID on each side in turn.
I also put a second pull request before or after the correct link.
The probe reported success for all six cases.

I used the existing check from the saved record for the default comparison.
The six cases now return 1 with `pr-link-conflict`. A valid fork with the same branch name on both sides returns 0.
The default comparison still reads three responses.

A separate test found that two incomplete records could agree.
The probe now rejects an empty branch name, a missing repository ID and a Boolean ID.
It requires positive integers for the pull request number and repository IDs.
For `pr-link-number`, check the number in the pull request and the link.
For `pr-link-branch`, check the repository ID and branch name on each side.
The probe reports the selected job result and merge order before it reports a conflicting link.

If the run lists more than one pull request, inspect the links. Select a run that identifies only the reviewed change.
A conflict does not establish that the job failed. The trial used simulated links. It cannot establish forge enforcement.

### Can an agent compare the merged files with the preview?

The [required job for PR 36](https://github.com/malivix/agent-harness-template/actions/runs/49033941241/job/150825137191) passed 66 seconds before merge.
The run had an empty list of PRs after the merge.
**Unverified.** The earlier observation showed the PR in the list. We did not retain the original response.
The PR still showed the job URL. The [squash commit](https://github.com/malivix/agent-harness-template/commit/87e10094a37add2fac854e660f3b43cd6c5ee623cbe09b8f424a991a523877cb) had the reviewed tree.

Use this optional trial for a direct squash. Use an existing local directory that supports hard links.
Replace `PR` and `RUN` with the numbers from GitHub. Replace `BASE` and `HEAD` with the full commit IDs from the independent review.
Use a new file for each observation.

1. Run `python3 -B -m unittest tools.test_merge_record`. Expect `OK`.
2. After CI passes on the open PR, run the first command below.
   Expect exit code 0 and `PR link and preview tree saved.`
3. Follow the [delivery procedure](../../../template/.agents/skills/ship-a-change/SKILL.md) through confirmation of the squash. Keep the worktree.
4. Before worktree removal, run the second command.
   Expect exit code 0 and `Saved PR link matches the job. The squash tree matches the preview.`
5. Keep the record outside the worktree if you need it later. Then complete the delivery procedure.

```sh
python3 -B tools/probe_merge.py PR RUN --reviewed BASE HEAD --save .artifacts/pr.json
python3 -B tools/probe_merge.py PR RUN --check .artifacts/pr.json
```

The preview must have the reviewed base and head as parents. The squash must have only the reviewed base as its parent.
The probe compares tree IDs, repositories, branches, commits, PR, event, run, attempt, job and completion time.
Each run response must list exactly this PR with the same branches, repositories and commits.
After merge, either response can have an empty list. The probe then uses the saved link for that response.
Both commands reject an incomplete list of jobs or runs, a newer PR run or a competing attempt on the same head.
A simulated push during the first trial left a stale record. The probe now reads the PR again before it saves the file.

The local record contains branch and repository names. Keep it private.
Anyone with write access can replace it. The reads cannot prevent another change after collection.
A match gives no authority to merge. The probe cannot verify an independent review, owner approval or merge queue results.

### Can a second checkout confirm a squash without the original file?

**Yes, if the reader has a trusted digest from before the merge.** Use this optional procedure for a direct squash.
The [original comparison](#can-an-agent-compare-the-merged-files-with-the-preview) still accepts the private file.

1. Use a new file for the open pull request after independent review and successful CI.
   Set `PR` and `RUN` to the numbers from GitHub. Set `BASE` and `HEAD` to the two full IDs from review.
   Set `FILE` to a private path in an existing folder that supports hard links.

   ```sh
   python3 -B tools/probe_merge.py "$PR" "$RUN" --reviewed "$BASE" "$HEAD" --save "$FILE" --checkouts
   ```

2. Require exit 0. Keep the 64 lowercase hexadecimal digits after `Record SHA-256` with the review evidence before merge.
   Keep the file private. The digest covers the exact saved bytes, including the final line feed.
   Follow the [delivery procedure](../../../template/.agents/skills/ship-a-change/SKILL.md) for the merge.
3. Start in a clean checkout with GitHub read access after the merge. Use the same numbers and IDs.
   Set `DIGEST` to the value recorded in step 2. Never calculate a replacement from the merged result.

   ```sh
   python3 -B tools/probe_merge.py "$PR" "$RUN" --reviewed "$BASE" "$HEAD" --check-digest "$DIGEST" --checkouts
   ```

4. Expect exit 0 and `Saved PR link matches the job. The squash tree matches the preview.`
   For `record-digest`, check the original file, run, attempt and merge. Keep a mismatch open.

The reader rebuilds the record from GitHub. It checks both repository IDs and names on the run and its history.
The digest covers the saved fields. It excludes the job logs and checkout ID.
Use [both checkout checks](#did-both-jobs-check-out-the-preview) to inspect those logs separately.
A person who can replace the digest can change the evidence. The digest cannot prove when the observation occurred,
who made it or whether the review was independent. An editable pull request description alone cannot establish that history.

**Trial on 2026-12-13.** A clean clone at `ddfb9c4` could not confirm PR 71 without the file.
At `2ac609b`, a second clone contained no original records.
We calculated the ten digests from retained files for PRs 62 through 71 after merge.
Each selected run had an empty list of pull requests. All ten comparisons passed with both job logs.
The median was 4.82 seconds with at most two comparisons at once.
We changed one digit of each digest. All ten comparisons stopped with `record-digest`.
This replay checks compatibility. It excludes the timing of the handoff and independent team use.

**Failure checks.** The previous probe accepted conflicting job fields and a different repository ID under the same name.
The reader now rejects duplicate fields. It limits each JSON response to 8 MiB and each saved file to 64 KiB.
Use regular files. Check the original response separately if it exceeds the limit.

Run `python3 -B -m unittest tools.test_merge_record tools.test_ci_checkouts tools.test_probe_merge`. Expect `OK`.
On macOS, two of 20 deliberate faults escaped the first run. One removed the final line feed.
The other bypassed the response reader. We added an earlier record digest and a command test.
The tests then caught all 20 faults. Review found two more gaps in the tests.
One test missed a blocked pipe. Another accepted a later error when the first response went unchecked.
The new trials isolate the first response and limit the pipe test to three seconds.
The JSON tests include nonstandard numbers, repeated keys and changes to individual bytes.

### Did both jobs check out the preview?

Use the [squash comparison](#can-an-agent-compare-the-merged-files-with-the-preview) with `--checkouts` on both commands.
The option applies to this project's hosted Linux workflow. It requires read access to both job logs.

1. Run `python3 -B -m unittest tools.test_ci_checkouts tools.test_merge_record tools.test_probe_merge`. Expect `OK`.
2. Run the comparison before the merge. Check the commit ID and the four printed summaries.
   Compare the base build times in the fast and full jobs separately. The jobs can overlap.
3. After the squash, repeat the comparison with the saved record. Keep the two results separate.
   The record stores the preview tree. It does not store job logs or the checkout ID.

The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_merge.py) checks one successful `fast` job and one successful `full` job from the same attempt as `required`.
The [log reader](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/ci_checkouts.py) checks the commit that Git printed during checkout.
Both IDs must match the open preview. After the merge, the common commit must have the reviewed parents and the squash tree.
The reader compares the merge base with the reviewed base. It separates the base summary from the branch summary.
It prints the reported build time when present. The time covers the base build only.
The optional profile name identifies the selected Cargo profile. It cannot verify compiler flags.
The saved digest covers neither the time nor the profile.

**Timing replay.** For the four job logs below, compare the time with the line before `merge-base run`.
Replace the time in each local copy with an unknown profile, `nan s`, hours, trailing text, a negative time or nothing.
All 24 edits passed the old prefix check. The new reader rejected all 24 and matched the four originals.

| PR | Fast base | Full base | Printed profile |
| --- | ---: | ---: | --- |
| [109](https://github.com/malivix/agent-harness-template/actions/runs/49182988954) | 45.7 s | 38.2 s | Absent |
| [110](https://github.com/malivix/agent-harness-template/actions/runs/49184854233) | 41.1 s | 46.9 s | `release` |

If the command returns 1, check the attempt, the log format and access to the logs.
The optional reader allows 20 seconds and 8 MiB for each job log. A larger log returns `checkout-size`.
Read the complete log separately. A missing log prevents confirmation. It gives no result for the tests.
The comparison cannot detect changes to the files after checkout or authenticate log text.
Check the workflow and the review separately. Keep the existing merge rules.

**Replay on 2026-12-13.** I used the last ten squash records at `eb41dc8` and the GitHub responses for each run.
The run responses had lost all ten PR links. The saved records supplied them.

| Pull request and run | Fast branch totals in each run |
| --- | --- |
| [53](https://github.com/malivix/agent-harness-template/actions/runs/49070596855), [55](https://github.com/malivix/agent-harness-template/actions/runs/49073715491), [58](https://github.com/malivix/agent-harness-template/actions/runs/49077756092), [60](https://github.com/malivix/agent-harness-template/actions/runs/49081440148), [61](https://github.com/malivix/agent-harness-template/actions/runs/49083309896) | 6 passed, 1 skipped |
| [54](https://github.com/malivix/agent-harness-template/actions/runs/49072170078), [56](https://github.com/malivix/agent-harness-template/actions/runs/49075470985), [57](https://github.com/malivix/agent-harness-template/actions/runs/49076069348), [59](https://github.com/malivix/agent-harness-template/actions/runs/49079420187), [62](https://github.com/malivix/agent-harness-template/actions/runs/49084322116) | 4 passed, 3 skipped |

Each full branch summary showed four passes and one skip. Each base summary showed one pass.
All 40 summaries showed zero failures, unknowns and deferrals.
The totals include REPORT in the pass count. They cannot identify the 30 skipped steps.

I changed only the local copy of each full job log. I kept the successful job results and saved record.
The first change replaced the checkout ID with the PR head. The second used an empty log with the original metadata.

| Input | Earlier comparison at `eb41dc8` | With `--checkouts` |
| --- | --- | --- |
| Original responses | 10 matches | 10 matches |
| Different checkout | 10 matches | 10 refusals |
| Missing log text | 10 matches | 10 refusals |

The earlier comparison never read the logs. The changes simulate missing or conflicting evidence.
This sample covers this repository only. It cannot establish adoption or the accuracy of reports in another team.

### Concurrent verification and recovery

At `db9a281`, a second local verifier entered the checkout while a program still held the first run open.
The overlap occurred only when the program changed the scratch setting.
Both direct and workspace commands failed the trial. A fixed checkout lock corrected both cases (R-122).

At `f3fd6ac`, eight queued runs finished after the first failed. All nine gate records matched their program output.
The ledger check verified ten records. A separate checkout ran while the first remained busy.
In a second trial, the probe stopped its own verifier. Two waiting processes completed.
The interrupted verifier left no completed gate. The ledger check verified two records.

This trial does not establish process cleanup after a crash. The trial releases the waiting shell program separately.
Let older runners finish before switching lock locations. Keep CI jobs in separate checkouts.
Deleting the lock during verification or sharing a network volume needs separate evaluation.

### Can a stopped verifier change a later result?

**Yes.** A program that outlives the verifier can replace output from a later check.
Use the [interruption procedure](../../../template/.agents/skills/ship-a-change/SKILL.md#after-an-interruption).
The [runner change](../../owner-queue.md) needs an owner decision on OQ-008.

The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_interruption.py) saves a valid input in a worker.
It stops the verifier or lets the step reach its timeout. Then it changes the input.
The retry copies the broken input to its output file. The worker writes the old value after that copy.
The retry tests the output and records both values. Each project uses local files without Git.

| First retry | Output from the earlier build | Defect detected | Next three checks |
| --- | ---: | ---: | --- |
| Shared output | 24/24 | 0/24 | All 72 skipped the test. |
| Separate output | 0/24 | 24/24 | All 72 found the defect. |

The next checks used the whole fast tier, `--step quick` and `--all-units`, in that order.
Each workspace retry also used `--all-repos` to select the child. This lets the trial observe step selection.
Without that option, the workspace can skip the unchanged child before the program filter applies.
After a false pass, the snapshot matched the broken input. The program had a `when_changed` filter.
Each skip gave the reason `no changed path matches`. The output from a skipped program supplies no evidence.
In all 48 trials, a new project with the same broken input failed. Each passed after repair.

#### Repeat the interruption trial

Use the debug runner from `b586f34` or the same runner sources in this change.
We ran each command three times on macOS and Linux ARM64.
The commands in steps 3 and 4 cover direct and workspace retries after both kinds of interruption.

1. In `runner/`, run `cargo build --locked --offline`. Return to the root.
2. Run `python3 -B tools/probe_contention.py --burst`. Expect exit 0. This control releases the worker separately.
3. Run `python3 -B tools/probe_interruption.py`. With the affected runner, expect exit 1 and four rows with `STALE`.
4. Run `python3 -B tools/probe_interruption.py --isolate`. This probe option changes only the output path for the retry.
   Expect exit 0 and four rows with `DETECTED`. Both versions must end each row with `fresh DETECTED REPAIRED`.
5. Run `python3 -B -m unittest tools.test_probe_interruption` and `python3 -B tools/probe_gate_reports.py`.
   Confirm the evidence checks and the installed links to the procedure.

Exit 2 invalidates the experiment. Inspect the local build and the timeout before repeating it.
The experiment controls write order. It cannot estimate incident frequency or establish that a process has stopped.
It excludes CI cancellation, network storage and Windows.

### Snapshot identity and memory

On Unix, a literal backslash can occur inside a file name.
The original snapshot combined two distinct paths. A new failing input then gave SKIP and exit code 0.
The [CLI cases](../../../runner/tests/no_vcs.rs) now require FAIL for the new path, a literal name and an ambiguous old snapshot.
An additional case verifies selection after a file removal during migration (R-123).

The [memory probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_snapshot.py) compares a control with a 32 MiB input.
It compares digests with Python's SHA-256 implementation at block, padding and read boundaries.
It changes only the final byte of the input and plants a failure outside the snapshot.
The runner must detect the change, run the program and keep the last successful snapshot.

| Runner | Control peak | Peak with large input | Increase |
| --- | ---: | ---: | ---: |
| `8a03dd7` | 10.20 MiB | 74.20 MiB | 64.00 MiB |
| `f3fd6ac` | 10.19 MiB | 10.19 MiB | 0.00 MiB at this precision |

The reader now uses a buffer for 64 KiB of input at a time (R-124).
The file list and digest map still grow with the number of paths.

### Can an excluded package break a workspace?

Yes. Use the [delivery procedure](../../../template/.agents/skills/ship-a-change/SKILL.md#check-and-deliver).
Run the wider gate for the workspace. Run each affected nonmember's own tests separately.

**Prediction.** Changing a local path dependency outside the member list can break a member without selecting it.
Cargo can [exclude a local package](https://doc.rust-lang.org/cargo/reference/workspaces.html#the-members-and-exclude-fields).
The [selector](../../../runner/src/verify/crates.rs) reads the members and keeps path dependencies with a member name.
It cannot follow an indirect dependency through an excluded package.

**Selection trial at `85969c2`.** I used Rust 1.100.0 on macOS with a single Cargo test step and no registry packages.
Each project had a consumer and another member. A local package named `support` returned 42.
Only the consumer tested that value. I changed it to 41.
I varied three conditions independently.

- Include or omit the root package.
- Use Git or a folder with a successful snapshot.
- Depend on `support` directly or through an excluded `middle` package.

The default fast command missed all eight failures. Four runs tested only the root. Four skipped the test step.
The wider command found the consumer failure in all eight projects. The default retry missed all eight again.
After repair all eight wider checks passed.

**Private runner trial.** The previous shared-input candidate also missed all eight.
I added workspace consumers of unresolved local paths and their dependents to the selection for any edit.
The candidate detected all eight failures on edit and retry. It also detected all four old false passes without Git.
It kept each old snapshot after failure. Four unrelated edits each ran one extra consumer test.
The next unchanged check skipped the test in all four projects.
In a 64-member workspace, 16 members used the excluded package through `middle`.
One unrelated member edit ran 17 tests in 0.85 seconds. The unchanged check ran none.
The shared edit ran 17 tests in 3.30 seconds. Its retry found the same failure in 0.25 seconds.
This proposal needs independent review and an [owner decision](../../owner-queue.md). It does not run a nonmember's own tests.

**Repeat the delivery check**

1. Build the runner in `runner/` with `cargo build --locked --offline`.
2. From the repository root, run `python3 -B tools/probe_cargo_paths.py -v`. Expect eleven tests and `OK`.

The [trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_cargo_paths.py) asserts the outcomes below. Each case changes only `support/src/lib.rs`.
It verifies the test name, result and exit code. For failures, it also compares the assertion text.
It rejects unrelated panics and incorrect values. The test output lists only the overall results.
The workspace has no root package. The consumer depends on `middle`, which depends on `support`.

| Edit | All workspace units | Separate middle test | Separate support test |
| --- | --- | --- | --- |
| Change the return value | Fail | Pass | Pass |
| Change the readiness flag | Pass | Fail | Pass |
| Reverse the package assertion | Pass | Pass | Fail |

All three commands passed before the edits and after repair. This trial uses one test per package.
It checks the response to the failure. It does not require the default selection to keep missing a test.

**Restore trial.** I restored the broken assertion with an old timestamp after a passing test in `support`.
The direct test returned 0 with the old folders. A new target folder alone gave the same result.
With new target and build folders, it returned 101 and reported `assertion failed: value() < 0`.
After repair, another fresh build passed. The repeatable trial uses new folders for both nonmembers after the restore and repair.

**Reader comparison.** I gave six readers the same case with no tests selected.
I checked for the wider gate, separate tests of both nonmembers, evidence for affected tests and a repeat after repair.
The first reader identified none of the five actions specifically. The next readers identified all five.
One requested a fallback for uncached dependencies. Another asked when to run the full tier.
I added both conditions. A core installation rejected the literal manifest path in a project without Rust.
I corrected the wording and repeated the installation. The final reader identified all five actions.
The skill grew by 117 words. Each version had one reader. The result cannot predict team performance.
A seventh reader checked a separate restore case. The reader required fresh target and build folders for both nonmembers.

### Can a shared input hide a Cargo failure?

**Prediction for Cargo.** A workspace with a package at its root can miss a failed member after a shared input changes.
Compare two workspaces with the same members. Put a package at the root of only one.
Change a workspace lint and a shared data file in separate trials.
Require a known compiler or test failure in the affected member. Check an unchanged member and a repair.
Compare `harness verify fast` with `harness verify fast --all-units`. Reject the workaround if it misses either fault.
Measure time and check which crates ran. Keep the runner and Rust pack unchanged.

**Result at `afe36d3`.** Yes. For these changes use `harness verify fast --all-units`.
The [selector](../../../runner/src/verify/crates.rs) assigns the path to the deepest package that contains it.
It checks the shared input list only for paths without an owner. The root package owns the workspace manifest.
Its list of dependents need not include other members.

**Git trial.** I installed the Rust pack in two local repositories with Rust 1.100.0 and cargo-nextest 0.9.152.
Each had two member libraries. One repository also had a root package. Each package had one test.
The first attempt omitted lint inheritance in the root package. Cargo warned and the clean check failed.
I enabled inheritance in every package. The initial commit ran all tests, so it could not distinguish the commands.
I created a work branch and committed a note to establish a distinct merge base.

I changed the inherited `unused_variables` lint from `allow` to `deny`.
Only the consumer had an unused variable. For the other fault I changed a file that the consumer reads with `include_str!`.
I had listed that file in `[scope] build_inputs`. I restored each change and verified all packages before the next change.

| Workspace | Fast command | Lint change | Shared data change |
| --- | --- | --- | --- |
| Root package | Default | Missed, 1.49 s | Missed, 1.18 s |
| Root package | `--all-units` | Detected, 1.45 s | Detected, 1.57 s |
| No root package | Default | Detected, 1.37 s | Detected, 1.59 s |
| No root package | `--all-units` | Detected, 1.22 s | Detected, 1.22 s |

Both missed checks reported nine passes and one skip. Each ran only the root test.
The wider command ran second. Caches and host load can affect the times.

**Short repeat without Git.** Run `python3 -B tools/probe_cargo_scope.py` after building the runner.
The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_cargo_scope.py) uses Cargo offline and one test per package.
It checks the gate, the quality record and the program output. Run `python3 -B -m unittest tools.test_probe_cargo_scope` to check the reader.
Exit 1 reports a missed fault. Exit 2 means invalid evidence. Exit 0 requires detection of both faults and passing controls.
The release and debug builds both returned 1. A private change checked shared paths before assigning them to the root.
It returned 0 and also detected both faults in both Git workspaces. The protected runner still needs [OQ-005](../../owner-queue.md).

**Larger trial.** I added two crates in a dependency chain and 60 independent crates to the two-package probe.
I used `--no-fail-fast` because Cargo stopped before the last test in the first attempt.
The release build ran all 64 tests in 12.61 seconds.
Changing a function in the first crate selected three tests. The consumer two edges away failed in 0.79 seconds.
After repair all three passed. A shared file change selected only the root test, which passed in 0.14 seconds.
The wider check ran all 64 tests and reported the consumer failure in 0.54 seconds. All 64 passed after repair.
These small libraries have no registry dependencies. Larger builds can take longer.

### Can an upgrade keep a false pass?

**Prediction.** Yes. A change to selection alone can pass both new edits and miss both old failures.
Test each fault in a separate folder without Git. Require detection on upgrade, on retry and after a new edit.
Reject the result if a failed check changes the snapshot or the wider check misses the failure.

**Repeat the trial**

1. Set `OLD` to the path of a runner built from `062c82d`.
2. Set `NEW` to the path of the candidate. To reproduce the current misses, use the same path for both.
3. Run this command from the project root.

   ```sh
   python3 -B tools/probe_cargo_scope.py --previous "$OLD" --binary "$NEW"
   ```

4. Look for `lint, upgrade: detected` and `data, retry: detected` with elapsed times.
   Check the exit code. Only exit 0 means the candidate detected both faults at each step.

The previous runner must pass both tests, then run only the root test after the edit.
The probe compares all version 3 paths and SHA-256 values with the project files.
The candidate must detect the planted failure before and after a check with `--all-units`.
After each repair, the probe checks the unchanged project. The candidate must skip the Cargo step.
The probe then repeats the edit after the first repair. The candidate must detect it again.
Each repair must pass both tests. Exit 1 means a missed fault. Exit 2 means invalid evidence.
A skip because no unit was selected counts as a miss only during replay. Other unexpected skips invalidate the trial.

**Result.** On macOS, the release build at `afe36d3` created both old snapshots.
The runner source was unchanged at `062c82d`. The three private builds used the debug profile.

| Candidate | First check | Retry | Edit after repair | Exit |
| --- | ---: | ---: | ---: | ---: |
| Original runner | 0/2 | 0/2 | 0/2 | 1 |
| Change selection only | 0/2 | 0/2 | 2/2 | 1 |
| Repeat checks on upgrade only | 2/2 | 2/2 | 0/2 | 1 |
| Change both | 2/2 | 2/2 | 2/2 | 0 |

Each ratio counts faults detected with default selection. The wider checks found both faults in every phase.
The first comparison on this Mac took five to seven seconds per trial with the tools installed.
The repeat with the additional record checks took six to 18 seconds per trial. Host load can vary.
I repeated the comparison in an offline Linux arm64 container with Rust 1.100.0.
I built four debug binaries from `062c82d` and private changes. The original build supplied the old snapshots.
The selection change on Linux also handled ambiguous member names. The file names in this trial matched exactly.
All four rows gave the same counts and exit codes. Each Linux trial took two to three seconds.
These measurements include the test projects but exclude the runner builds. Both systems used the same host.
A runner that already detected the first fault could not create the required old state. The probe returned 2.
In a separate control I switched to the first partial change only on retry. The probe reported both misses.
I also added one byte to the snapshot after a failed check of a new edit.
The first probe missed the extra byte. The revised probe returned 2.

**Review controls.** A symlink to a valid snapshot forced recovery.
The probe at `5efd0e3` returned 0 for the selection change because recovery selected all packages.
It also returned 0 after a failed check replaced a snapshot with an identical copy.
The revised probe returned 2 for both. It requires a regular UTF-8 file and checks the file identity, times and bytes.
The probe at `e2d98bf` missed edits to both source files during a wider check.
Those edits caused a later retry to select both packages. The revised probe checks the project inputs before and after each command.
It compares the gate counts, log paths and findings with the Cargo output.
The final failure record must agree with the gate. Each error must identify the expected source location.
The [output reader](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/cargo_scope_output.py) compares test names with the executables that Cargo ran.
It requires the expected failure in the consumer, including the two values in the failed assertion for the data case.
The trial checks the package folders. It compares each output stream in order. It expects the diagnostics from Rust 1.100.0.
Other versions can give different messages. A pending marker invalidates the trial, even if the marker is a broken link.
An earlier trial blocked on a named pipe. This small trial reads regular files of up to one MiB each.
It checks at most 128 project entries and 128 run folders per scan. These limits apply only to the trial.
A snapshot version above the Rust integer limit forced recovery and hid both selection errors.
The reader now checks the version range. An unchanged check also exposed a version the candidate could write but could not read.
These comparisons cannot detect every intermediate write.

**Separate check on a case-insensitive volume.** I renamed the member folder to `crates/Consumer`.
The manifest still named `crates/consumer`. I changed the expected value in the member test.
The default command checked only the root. The wider command detected the failed assertion.
I repeated this trial with the combined private build. The default check caught the change to `Consumer`.
It also caught the fault when both names were `consümer`.
It missed the fault when only the folder used an uppercase `Ü` or a separate combining mark for the two dots.
The wider check caught all four faults. All four repairs passed. A second run gave the same results.
Use the wider command for different spellings. Repeat it after repair. The [delivery skill](../../../template/.agents/skills/ship-a-change/SKILL.md) includes this case.
The portable trial uses matching names. The runner changes still need [OQ-005](../../owner-queue.md) and independent review.

### Can the tests detect a missing retry?

[Issue 46](https://github.com/malivix/agent-harness-template/issues/46) covers the order of the checks and the evidence reader.
**Prediction.** The tests at `b298d9e` pass when the trial omits the retry.
In a temporary copy, remove only the retry. Compare the tests before and after the change.
Use a fake runner with two projects. Miss only one retry and require exit 1. Detect every fault and require exit 0.
Reject the change if the tests accept the missing retry or if any of the four builds changes its result.
Check the record comparisons in memory. Keep the tests for files and links. Keep the trial optional.

**Result.** All 56 original tests passed without the retry.
The new tests detected its removal in the control and in both cases with a missed retry.
A separate test checks the command arguments. Only the wider check uses `--all-units`.
The 67 focused tests passed on macOS with Python 3.9 and 3.14.
The four builds gave the same results as in the [upgrade trial](#can-an-upgrade-keep-a-false-pass) on macOS and Linux arm64.
Both systems used the same host. The private builds still need independent validation.

The first 66 tests still passed when the adapter discarded the log.
The revised tests run the adapter. A fake external command writes the records that the adapter reads.
The command test checks the returned log. It detected the missing log in three cases.

**Repeat the negative control**

1. Run `python3 -B -m unittest tools.test_probe_cargo_scope` at the repository root. Expect `OK`.
2. Copy `tools/` to a temporary directory. Keep the original files unchanged.
3. Edit the copy of `probe_cargo_scope.py`. Remove `, Mode.RETRY` from the tuple that starts with `Mode.UPGRADE`.
4. Run `python3 -B -m unittest tools.test_probe_cargo_scope` from the parent of the copied `tools/` directory.
   Expect `FAILED (failures=3)`. Check that all three failures name `ReplaySequence`.

### Can all units pass with an old test binary?

**Prediction.** Yes. A file from a backup can have new contents and an old modification time.
Check whether the affected test runs. Then change only the build folders.
Reject a recovery command if it misses the fault or fails after repair.
Keep the normal gate. Limit the extra build to recovery.

**Result.** In a two-package workspace, I prepared a broken source file before the first build.
I replaced the good file after that build. The two files each had 140 bytes.
The default check and `harness verify fast --all-units` both reported a pass for the broken test.
Only the file time changed before the next wider check. It compiled the package and found the fault.
The same input failed in a new build folder. Both tests passed after repair.
I repeated the trial with and without Git on macOS and Linux arm64 with Rust 1.100.0 on one host.
The macOS release build and the Linux debug build used the same runner source as `f190443`.

**Two kinds of error.** A link to a member can cause a selection error.
The manifest named `crates/consumer`. The real folder was `crates/source`.
After a source edit, the default check ran only the root test. The wider check found the failed member.
After I pointed the link to an existing broken copy, even the wider check passed with the old build.
Direct Cargo tests also missed the failure. A new build found it.

**Repeat the restore without Git**

1. Use Rust 1.100.0 and put the runner on `PATH`. Start at this repository's root.
   Create a temporary project outside Git. Expect `Project ready`.

   ```sh
   export RUSTUP_TOOLCHAIN=1.100.0
   work=$(mktemp -d) &&
   python3 -B - "$work" <<'PY'
   import os
   import sys
   from pathlib import Path
   from tools.probe_cargo_scope import setup

   work = Path(sys.argv[1]).resolve()
   root = work / "app"
   setup(root, os.environ)
   (root / ".cargo").mkdir()
   (root / ".cargo/config.toml").write_text('[build]\nbuild-dir = "../intermediate"\n')
   source = root / "crates/consumer/src/lib.rs"
   (work / "restore.rs").write_bytes(source.read_bytes().replace(b'"ok"', b'"no"'))
   print("Project ready")
   PY
   ```

2. Run `cd "$work/app" && harness verify fast --all-units`.
   Open `quick.log` in the reported folder. Look for `check_consumer ... ok` and `check_shell ... ok`.
3. Run `mv ../restore.rs crates/consumer/src/lib.rs && harness verify fast --all-units`.
   Inspect the new `quick.log`. On this host the old binary reports `check_consumer ... ok`.
4. Run `CARGO_TARGET_DIR="$work/new" harness verify fast --all-units`.
   Look for `check_consumer ... ok` without `Compiling consumer` in the new log.
   If Cargo compiles the member and detects the failure, record that result. The trial did not reproduce the miss.
5. Run the test command directly in the same project with two new folders.

   ```sh
   CARGO_TARGET_DIR="$work/target" CARGO_BUILD_BUILD_DIR="$work/build" \
     cargo test --offline --locked --workspace --lib
   ```

   Expect exit 101 and `check_consumer ... FAILED`. Check for `shared data changed` and the values `"ok"` and `"no"`.
6. Restore `"ok"` in the assertion in `crates/consumer/src/lib.rs`. Repeat step 5 with two other empty folders.
   Expect exit 0 and a pass for each test. Leave the project folder. Remove only the temporary folder that step 1 created.

**Repeat the variants**

1. Use a new project for each case. For default folders, omit both lines that set up `.cargo` in step 1.
   Expect step 4 to detect the fault with the new target folder.
2. For the link case, run these commands after step 1 from this repository's root.
   Check that the link points to `first` and that the second copy contains the fault.

   ```sh
   (
     cd "$work/app/crates" &&
     mv consumer first && cp -R first second &&
     mv "$work/restore.rs" second/src/lib.rs &&
     ln -s first consumer && readlink consumer && grep '"no"' second/src/lib.rs
   )
   ```

3. Run step 2 of the restore trial. In step 3, replace the `mv` command with
   `unlink crates/consumer && ln -s second crates/consumer`. Run the same wider check.
   Expect the same false pass. Repeat steps 4 and 5.
4. For the repair in step 6, run `unlink crates/consumer && ln -s first crates/consumer`.
   Confirm that both tests pass with new folders. Repeat with the other folder setting.

The [Cargo configuration reference](https://doc.rust-lang.org/cargo/reference/config.html#buildbuild-dir) describes the two folders.
At `2994db7`, the runner kept `CARGO_TARGET_DIR` and filtered `CARGO_BUILD_BUILD_DIR`.
The [restore trial](#can-a-fresh-target-still-run-the-old-test) checks the fix.
A project can change the environment. A direct test gives separate evidence. It cannot certify the other gate steps.

**Rust pack control.** On macOS, I used the pack's test step, report settings and pinned nextest 0.9.152.
I tested a restore and a link change with default and separate build folders in temporary projects without Git.
I checked the process result, gate records for runner commands, new JUnit reports and both test names.
To repeat the comparison, use these changes to the trials above.

1. Copy the Rust pack's `.config/nextest.toml`, `harness/tools.toml` and pinned nextest installation from a prepared project.
   Include the tool digest. Check that `.harness/tools/bin/cargo-nextest nextest --version` reports `0.9.152`.
2. Replace the temporary `quick` step with the installed Rust pack's fast `test` step.
   In the quality row, set `step = "test"` and `tool = "cargo-nextest"`.
   Check the gate row and both names in the JUnit report after each run.
3. Use the [original command](https://github.com/malivix/agent-harness-template/blob/0d9a8c1/template/.agents/skills/ship-a-change/SKILL.md#check-restored-cargo-inputs) for this comparison and the repeat after repair. Keep the reports separate.
   Expect the failed assertion before repair and two passes after repair.

| Command with the broken input | Default folders | Separate intermediate folder |
| --- | ---: | ---: |
| All units with the old build | 0/2 | 0/2 |
| All units with a new target folder | 2/2 | 0/2 |
| Original direct command | 2/2 | 2/2 |

Each ratio counts failures detected. The direct command gave exit 100 and `1 passed, 1 failed, 0 skipped`.
All four repairs gave exit 0 and `2 passed, 0 skipped`. Each direct check took 0.574 to 0.601 seconds.
These times include compilation of two small packages. They do not predict the cost for a large workspace.
The procedure cannot repair an existing cache. We have no Windows result or independent team trial.

**Cost on the runner.** In a temporary archive of `f190443`, I changed the fallback for a missing path in `real_path.rs`.
I prepared the faulty and original files before the first build. I kept the test unchanged.
I ran `cargo test --offline --locked --lib real_path::tests::canonical_keeps_a_missing_path -- --exact` in `runner/` on macOS.
The cached test passed in 0.051 seconds after I restored the faulty file.
With new folders, the same test failed in 13.694 seconds.
When I restored the original file, the second build still failed in 0.047 seconds.
Another fresh build passed in 13.618 seconds. These single observations include local build time.
Use new folders after repair, too.

### Can the recovery command miss a library defect?

**Yes.** At `0d9a8c1`, the [command](https://github.com/malivix/agent-harness-template/blob/0d9a8c1/template/.agents/skills/ship-a-change/SKILL.md#check-restored-cargo-inputs)
rebuilt the nextest binaries. It missed a failure in a documentation test and a Clippy warning.
Run the [three checks](../../../template/.agents/skills/ship-a-change/SKILL.md#check-restored-cargo-inputs) after a restore or a link change.
Keep the normal gate. A pass in one command cannot clear a failure in another.

**Repeat the trial.** Use Rust 1.100.0 and nextest 0.9.152 on macOS.

1. Prepare the two packages from the [restore trial](#can-all-units-pass-with-an-old-test-binary).
   Use the Rust pack control. Copy the fast steps `clippy`, `test` and `doctest` and their quality rows.
   Keep the gate header and the quality file version. Omit the temporary `quick` step and its row.
   Replace the member's `src/lib.rs` with this file.

   ```rust
   /// Return the cycle limit.
   ///
   /// ```
   /// assert_eq!(consumer::limit(), 7);
   /// ```
   pub fn limit() -> u8 { 7 }

   #[test]
   fn positive() { assert!(limit()>0); }
   ```

2. Save two copies before the first build. In one copy, change only `{ 7 }` to `{ 8 }`.
   Run `harness verify fast --all-units`. Expect a pass for all three steps.
3. Move the faulty copy over the member file. Keep its original modification time.
   Repeat the gate. Examine the result for `limit` in `doctest.log`.
   Run the recovery command with `targets=with-lib`. Expect exit 101 with `left: 8` and `right: 7`.
4. Restore the good copy. Repeat the gate and the recovery command. Expect exit 0 from both.
5. Start again for the other two cases. For the Clippy case, use `{ 7+0 }` as the fault. Expect `identity_op`.
   For the unit case, use `assert!(consumer::limit() < 10);` in the example throughout the trial.
   Change the return value to zero in the faulty copy. Expect `positive` to fail.

| Restored fault | Cached gate | New command | Checks after the failure |
| --- | --- | --- | --- |
| Library returns 8 instead of 7 | Pass | Exit 101 | Clippy did not run. |
| Addition of zero | Pass | Exit 101 | Clippy ran last. |
| Zero limit | Pass | Exit 100 | Documentation tests and Clippy did not run. |

I used a temporary project without Git. The gate skipped generated drift because the fixture has no policy file.
Each row gave the same result with the default folders in sh and a separate build folder in zsh.
The command detected all six faults in 0.588 to 1.099 seconds each. All six repairs passed in 1.071 to 1.144 seconds each.
The earlier file and link trials also detected all four faults and passed after repair.
A binary package without a library passed with `targets=no-lib`.
Ten shell cases with substitute tools passed in each of sh, Bash, dash and zsh on macOS.
The Linux container on the same host covered sh, Bash and dash with substitute tools only.

### Can recovery checks share temporary files?

**Yes.** At `1e86143`, separate Cargo build folders still allowed two false passes.
I ran the [recovery command](../../../template/.agents/skills/ship-a-change/SKILL.md#check-restored-cargo-inputs)
before and after the change on macOS with Rust 1.100.0 and nextest 0.9.152.
Both `sh` and `zsh` gave these exit codes.

| Case | Before | After |
| --- | --- | --- |
| Reader alone, no file | 100 | 100 |
| Writer in another checkout | 0 | 0 |
| Reader while the writer waits | 0 | 100 |
| Documentation test uses a file from a unit test | 0 | 101 |
| Documentation test makes its own file | 0 | 0 |
| Clippy reports `identity_op` | 101 | 101 |

For the documentation case, a unit test wrote `sample-output` in the temporary folder.
The example checked for the file. The revised command stopped before Clippy.
I made the example write its own file. It passed. Changing a return value from `7` to `7 + 0` then stopped Clippy.

#### Repeat the overlap

1. Prepare two disposable library packages, `reader` and `writer`, with lock files and the Rust pack's nextest settings.
   Save the recovery command as a shell script. Export its absolute path as `check`.
   Export the absolute tools folder as `tools` and set `export targets=with-lib`.
   Set `export TMPDIR="$(mktemp -d)"` in a disposable shell. Use the same parent for both packages.
2. Add a unit test to both packages. Read `std::env::temp_dir().join("sample-output")` with `std::fs::read_to_string`.
   Compare `.as_deref().ok()` with `Some("ready")`. In the writer only, write `ready` before the read.
   After the assertion, let the writer create `read` in its package folder and wait up to 16 seconds for `go`.
3. Run `(cd reader && sh "$check")` alone. Expect `left: None` and exit 100.
4. Save the following commands as `overlap.sh` beside both packages. Run `sh overlap.sh`.
   Expect `Use a fresh pair.` because step 3 left a report. Keep both packages for comparison.
5. Prepare a second pair as in steps 1 and 2. Run `sh overlap.sh` beside the new packages.
   Expect `writer 0 reader 100`. The old command gave `writer 0 reader 0`.
   Confirm the missing value in `reader.log` and the test failure in `reader/target/nextest/default/junit.xml`.

```sh
for item in reader/target/nextest/default/junit.xml writer/target/nextest/default/junit.xml writer/read writer/go; do
  if test -e "$item" || test -L "$item"; then
    echo "Use a fresh pair." >&2
    exit 1
  fi
done
(cd writer && sh "$check") > writer.log 2>&1 &
writer=$!
for second in 1 2 3 4 5 6 7 8 9 10; do
  test -f writer/read && break
  sleep 1
done
test -f writer/read || { touch writer/go; wait "$writer"; exit 1; }
reader_code=0
(cd reader && sh "$check") > reader.log 2>&1 || reader_code=$?
touch writer/go
writer_code=0
wait "$writer" || writer_code=$?
printf 'writer %s reader %s\n' "$writer_code" "$reader_code"
```

With two workers in one nextest step, a reader still passed after a second test wrote the file.
Separate names exposed the missing write. Both tests passed after each wrote its own file.

For a quick repeat after building the runner, run `python3 -B -m unittest tools.probe_cargo_paths.CargoRecovery`.
Expect `OK`. The seven checks use the installed text and substitute tools.
They cover command arguments, warning policy, report location, binary packages and early exits.
All seven passed on macOS and Linux ARM64. The real nextest trial ran only on macOS.

Each step now sets `TMPDIR`, `TEMP` and `TMP` to its own absolute path. Tests in one step still share that path.
This cannot isolate a fixed path or repair a test. Keep conflicting results open until you find the cause.
The [runner collision](../../owner-queue.md) remains open under OQ-003.

### What does a fresh build cost on a real workspace?

**The cached build missed the defect in 1,354 tests.**
I used an archive of [ripgrep 16.0.0](https://github.com/BurntSushi/ripgrep/tree/669cb4c755db20b26c3af3d923c042ae224c7496)
with ten packages. I kept the original lock file and added the Rust pack's nextest settings.
On macOS I used the same tool versions as above with cached dependencies and one nextest worker.
I excluded [15.1.0](https://github.com/BurntSushi/ripgrep/blob/af60c2de9d85e7f3d81c78601669468cf02dabab/tests/util.rs#L176)
from the comparison. Its integration tests looked for `../rg` in a location without that executable.

1. Prepare an old copy of `crates/globset/src/lib.rs`. Replace `self.len == 0` with `self.len == 1` in the copy.
2. Set `NEXTEST_TEST_THREADS=1` for the direct commands.
   Run the nextest command from the recovery procedure with the default build folders. Expect `1354 passed, 1 skipped`.
3. Restore the faulty copy with its old file time. Repeat nextest with the same folders and then with two new folders.
   Compare the new reports and the output. Repeat both commands after repair.

| Input | Cached nextest | Nextest with new folders |
| --- | --- | --- |
| Fault | 1,354 passed in 19.393 s | `glob::tests::basename_class` failed in 11.361 s |
| Repair | 1,354 passed in 19.589 s | 1,354 passed in 30.687 s |

Times include the build. The failed run stopped after 12 tests.
The [grep-regex test](https://github.com/BurntSushi/ripgrep/blob/669cb4c755db20b26c3af3d923c042ae224c7496/crates/regex/src/matcher.rs#L658-L662) has `#[ignore]`.
The command `cargo nextest list --locked --workspace --run-ignored ignored-only` listed only `grep-regex matcher::tests::candidate_lines`.
The test with the same name in `grep-pcre2` passed in the control.
The three successful repeats had the same package and test names as the control.

**Scheduling.** With the original sources, I removed the worker limit and added `--no-fail-fast` for six cached runs.
For runs 2, 3 and 6, I added this group to the temporary nextest settings.

```toml
[test-groups.temporary]
max-threads = 1

[[profile.default.overrides]]
filter = 'package(=ignore)'
test-group = 'temporary'
```

All six ran the same 1,354 tests. Without the group, three, five and four tests failed in `ignore`.
Several failures reported missing temporary files. With the group, all three runs passed in 3.231 to 3.413 seconds.
This comparison does not establish the cause of each failure.

**Limit.** I ran the new recovery command twice in a Git clone with the group and unchanged sources.
Each run passed 1,354 tests and 23 documentation tests.
Each skipped the `grep-regex` test and ignored [two byte listings in grep-cli](https://github.com/BurntSushi/ripgrep/blob/669cb4c755db20b26c3af3d923c042ae224c7496/crates/cli/src/lib.rs#L51-L61).
Clippy stopped both runs with nine warnings in `grep-matcher`.
The first run took 18.862 seconds. The repeat took 18.402 seconds and returned 101.
The project did not pass the complete check.
These local trials give no result for a team installation, hosted CI or other machines.

### Selection in a large project

At `f3fd6ac`, the [selection probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_units.py) used 128 units with 32 files each.
Each program printed its unit path and looked for a fault marker. The probe checked the executed paths and saved results.

| Change | Programs | Outcome | Repeat time |
| --- | ---: | --- | ---: |
| Initial run | 128 | All passed | 2.01 s |
| None | 0 | SKIP | 0.21 s |
| Fault in the last unit | 1 | Correct failure | 0.22 s |
| Shared input with the fault still present | 128 | Correct failure | 1.86 s |

Both failed runs left the successful snapshot intact.
These are shell programs on a local disk. The trial excludes compilation and service startup.

### Ledger growth and interrupted writes

The [ledger probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_ledger.py) builds a valid history from a runner record.
It computes each link with Python and checks the chain before and after the trials.
The table shows median times for five focused retries of the same shell program, without Git.

| Debug runner | Empty history | 20,000 earlier runs |
| --- | ---: | ---: |
| `8f28893` | 47.1 ms | 145.2 ms |
| `3219a16` | 54.2 ms | 72.1 ms |

Each trial detected a planted failure and retained all 16 notes from eight concurrent writers.
A separate Git trial recorded one flaky result after one failure and two passes on the same clean commit.
Appends still scan the file for the previous anchor. The time can grow with the number of records.

A simulated cut in a UTF-8 character previously let an unreadable file pass verification.
The runner now reports the line, links the next record to its bytes and reads the new note (R-125).
A test also checks that an append preserves an unreadable anchor.
This experiment tests a damaged file. It does not simulate loss of power.

### Interrupted verification writes

The [recovery probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_recovery.py) limits the size of files that one test process can write.
The control at `b13d491` failed all three trials. At `6689538`, all three passed in each of three repetitions on macOS.

| Fault | Control | Result after correction |
| --- | --- | --- |
| The gate write stops early. | An incomplete gate hides the previous failure. | The blocked report cites the previous failure. The next verification checks the repair. |
| The snapshot write stops at 2,048 bytes. | The command exits 4 but publishes success. The next run skips the removal. | The previous snapshot stays intact. The next check detects the removal. |
| The operating system stops the writer at the same limit. | The runner leaves a damaged snapshot and two completed ledger entries. | The runner leaves one completed entry. The next check detects the removal. |

An independent review identified a second risk at `c03cfd1`. Readers could see a successful gate before the snapshot rename.
The [reader test](../../../runner/src/commands/blocked.rs) now checks the interval between the two renames.
The blocked report must still show the previous failure. The pending snapshot cannot justify a skip.
Only a successful complete run of that tier clears the marker (R-129).
The [CLI tests](../../../runner/tests/no_vcs.rs) also cover damaged history in all three tiers.

The repeat selection trial at `6689538` took 0.23 seconds for one changed unit and 2.21 seconds for all 128.
The probe does not test a power failure, directory durability or network file systems.
A process that stops during a write can leave a private temporary file.

### Pack review

The independent review of PR 32 at `d9c5c24` found four defects despite a successful CI result.
PR 32 merged at `4a94855`. The two independent reviews of the follow-up at `b13d491` found no remaining blocker.
[GitHub CI](https://github.com/malivix/agent-harness-template/actions/runs/49028346747) passed fast checks and rejected the protected changes without owner approval.
This tests the current project. The first run in an adopter remains open.

| Case | Correction |
| --- | --- |
| A compiler input changes outside the original TypeScript file list. | `622913d` includes module and JavaScript files. |
| A shell pipeline hides a failed test. | `622913d` checks recognized failure counts. |
| An invalid pack request affects the next upgrade. | `11a8a15` checks all requested packs before writing. |
| A pack addition deletes a local comment. | `8d3f364` edits selected arrays and keeps comments over two upgrades. |

## Repeat the short trials

Use the local dependency cache. Run the commands from the repository root.
The contention trial requires a POSIX host. The recovery and memory probes support macOS and Linux.

```sh
(cd runner && cargo build --locked --offline --bin harness)
python3 -B tools/probe_contention.py --burst
python3 -B tools/probe_ledger.py
python3 -B tools/probe_recovery.py
python3 -B tools/probe_snapshot.py
python3 -B tools/probe_units.py --units 128 --files 32
python3 -B tools/probe_template.py
```

## Next experiments

1. Repeat the [build comparison](../../research/measurement/2026-12-13-ci-builds.md) on a hosted Linux runner.
   Measure both builds, the checks and the complete job. Keep the current settings until a separate decision.
2. Collect CI and team evidence in an authorized adopter. Record only counts and references that the team permits.
   Keep evaluation inputs separate from development fixtures.
3. Compare local and remote workers with separate environments.
   Record actual test IDs and missing results. Keep the evaluation independent of the development fixtures.

### Can one CI timeout block the next check?

**Yes.** At `1bf086f`, the runner waited for one program at a time.
It stopped the direct child at timeout. A worker kept the build lock.
The next check spent its entire allowance waiting.

| Trial | First step | Next step |
| --- | --- | --- |
| macOS, two Clippy checks, no delay | Pass | Pass |
| Old runner, delay, shared target | Timeout | Timeout waiting for the build lock |
| Old runner, delay, separate targets | Timeout | Pass |
| New runner, delay, shared target | Timeout | Pass |
| Linux, denied execution of /bin/kill, lock fixture | Timeout and cleanup error | Timeout |

Each Clippy check selected one package with all targets in a new two-package workspace.
The first build script waited for a release file beyond its two-second limit. The second package was independent.
The trial kept the same schedule, crate selection and deadlines.

To repeat the [lock test](../../../runner/tests/ci_base.rs) on Linux or macOS, run this command in `runner/`.

```sh
cargo test --locked --offline --test ci_base ci_timeout_releases_a_worker_build_lock
```

Check for one passing test. A worker locks a file and signals readiness. Only the test can release it normally.
The first step must time out. The next step must acquire the same lock before the test releases the worker.
On Linux, the old code failed this test. The changed code passed on both hosts.
A separate Linux container denied execution of `/bin/kill`. The log kept the timeout and named the cleanup error.
In a second container trial, a substitute signal helper stopped responding. The first implementation reached the nine-second outer limit.
With bounded cleanup, both affected steps returned timeout and printed `ci-group-timeout` before that limit.
The runner allows one second for the signal helper and one second per child it must reap after a kill request.

The [runner](../../../runner/src/verify/run_step.rs) uses a separate group only for CI on Linux and macOS.
This does not cover local interruption, Windows, detached workers or cancellation of the verifier itself.
Keep [isolated retries](#can-a-stopped-verifier-change-a-later-result). OQ-008 remains open.

### Can a test outlive nextest?

Yes. At `faa22e6`, a hard stop left a test in its own group with the build lock.
On an offline Linux ARM64 worker, nextest 0.9.152 ran one test. Each row shows six trials per test type.

| Before KILL | Ordinary test released the lock | Test that ignored TERM released the lock |
| --- | ---: | ---: |
| No signal | 0 | 0 |
| TERM, wait 50 ms | 6 | 0 |
| TERM twice, wait 25 ms after each | 6 | 6 |

For this comparison, signal only the runner group. Check the lock 40 ms after the runner exits.
The [CI change](../../../runner/src/verify/run_step.rs) reserves two 50 ms slots for TERM and 900 ms for KILL.
The original step deadline still decides the result.

Repeat with two one-second steps under `verify fast --ci`. Prebuild the test with a fresh target.
Run `cargo nextest run --locked --offline --no-tests=fail --retries 0` first.
Have the test lock a file for eight seconds. Confirm the test and runner have different group IDs.
Have the next step acquire the same lock. Release any survivor before the next trial.
Both versions failed the first step in all 12 runs. The next step passed 0 times before and 12 times after.

Run `cargo test --locked --offline --test ci_base ci_timeout_` in `runner/`.
All three tests passed on macOS and Linux. Removing KILL on Linux left a resistant worker holding the lock.
Restoring older source timestamps reused that faulty binary. A fresh build passed.
This trial excludes external cancellation and workers whose runner cannot stop them.

### How many Git commands does the test inventory need?

At `4becbd5`, reading 24 files started 73 Git commands. Reading one started four.
If a branch moved after the directory scan, the old reader could return the new text.
The CI caller supplies a commit ID. The moving branch test exercises the reader directly.

The [reader](../../../runner/src/git/blobs.rs) now resolves the commit once. It lists the tree and requests blobs by ID from one Git process.
Each response must match the ID, type, byte count and separator. No source cache survives the check.
The listing comparison uses the same package paths as the source comparison.

| Trial | Git commands before → after | Step times before | Step times after |
| --- | ---: | ---: | ---: |
| Linux, source, 120 modules | 404 → 36 | 636, 290 ms | 38, 49 ms |
| Linux, source, 1,200 modules | 3,644 → 36 | 4,099, 2,533 ms | 333, 210 ms |
| macOS, both lists and source, 120 modules | 418 → 43 | 13.78, 7.43 s | 3.56, 3.50 s |

Use one crate with a distinct test in each module. Delete one test on a branch.
Run `harness verify full --step test-integrity` with each debug runner.
Compare the complete step records. Count Git command names with `GIT_TRACE2_EVENT`.
The Linux ARM64 container ran each version twice per size. Each found the removed test.
The macOS trial used `--ci` with a simulated push and nextest 0.9.152. After one warmup, run the old, new, new and old versions in sequence.
All four found the same removal twice, in the source and in the test list.
Time each nextest process separately. Exclude its internal Git commands from the count.
The new head listings took 0.27 and 0.29 s. The base listings took 2.13 and 2.48 s.
Host load varied. These timings do not predict hosted build time.

**Reader failures.** A substitute Git process added bytes after a valid response, exited with code 42 after valid responses or stopped responding.
At `0cfc573`, the first two trials passed and the third reached the five-second outer limit.
The revised reader checks the final EOF and exit status. It reports `git-inventory` on failure.
A Git response or idle request can take up to 60 s. The reader allows one second for exit and one for cleanup.
A tree listing can use 256 MiB, a blob 128 MiB and its header 128 bytes.
These are per-input limits. A large tree still needs memory for the index and parsed syntax.

Repeat the [regression tests](../../../runner/src/git/tests.rs) in `runner/` with `cargo test --locked --offline --lib inventory_`.
Check a moving ref, changes in six manifests and constant command counts. Unix also tests raw path bytes.
The two nextest builds still need separate measurements on a large CI worker.

**Cleanup control.** Remove the call to `stop_child` in a disposable clone.
The original timeout test still passed. The new test failed because Git kept its output open.
With cleanup present, the test observed EOF while it still held the input pipe open.

### Where does test discovery spend time?

Use the 120-module macOS trial above. Add serde_json 1.0.154 to the sample crate. Remove one test.
Use nextest 0.9.152 with Cargo offline. Start with empty build folders and keep the head folder.
Use the normal checkout for each fresh base. For reuse, set `CARGO_TARGET_DIR` only for the base process.
Give it a separate folder outside the temporary checkout. Keep that folder between runs.

| Run in order | Head list | Base list | Compare | Whole step |
| --- | ---: | ---: | ---: | ---: |
| Original runner at `5ae1579` | — | — | — | 6,501 ms |
| Fresh base | 316 ms | 3,831 ms | 200 ms | 4,558 ms |
| Fill separate folder | 307 ms | 3,155 ms | 197 ms | 3,827 ms |
| Reuse | 343 ms | 910 ms | 258 ms | 1,624 ms |
| Fresh base | 323 ms | 3,320 ms | 312 ms | 4,159 ms |
| Reuse | 378 ms | 930 ms | 311 ms | 1,772 ms |

Compare the complete `test-integrity.json` records. All six matched. Each found the removal in source and in the test list.
An external timer around each nextest process fit within the reported phase. The step also includes checkout, cleanup and other work.
The runner still builds both lists. The experiment used one machine and unchanged build inputs. It did not test a shared cache.

Run `cargo test --locked --offline --test ci_base inventory_` in `runner/`.
Check the removal, both failed lists and a base without Cargo. A failed base list must still leave a cleanup time.
Next, measure both builds on a large Linux worker. Test a change to generated tests before enabling reuse.

### Can two short lists exceed one deadline?

Yes. In a disposable project, set `timeout_s = 1` on `test-integrity` in the base and head.
Run `harness verify full --ci --step test-integrity` on a branch with a merge base.
Replace nextest with a lister that waits on a held file lock before printing `{"rust-suites":{}}`.
Use a two-second wait on one side or 650 ms on each. Check the exit code and `timing.json`.

| Linux ARM64 | At `9eab987` | With a shared deadline |
| --- | --- | --- |
| Head waits | Pass | Timeout at head |
| Base waits | Pass | Timeout at base, checkout removed |
| Both wait | Pass, 655 + 654 ms | Timeout, 657 + 350 ms |
| Close both pipes before waiting | Unmeasured | Timeout after EOF |
| Write 1 MB to stderr and a valid list to stdout | Unmeasured | Pass |
| Release the lock | Pass | Pass |

Each timed run allowed cleanup after the limit. The timed commands left one worktree.
A first implementation read the output files after the lister exited. It accepted a valid list while a worker held the output open.
The [new reader](../../../runner/src/verify/run_step/listing.rs) waits for both pipes before it reaps the leader.
A detached process can still outlive the runner. Retry in a fresh checkout after an interrupted run.

In `runner/`, run `cargo test --locked --offline --test ci_base inventory_timeout` on Linux or macOS.
The tests require a free build lock while the test still holds the worker's release lock.
They cover both Rust lists, a worker that outlives the lister and a language-neutral base list.

**Real builds.** Repeat the 12-module variant of the macOS sample above with nextest 0.9.152.
At one second, the original runner passed in 5.746 s. The new runner failed in 1.047 s including cleanup.
At 30 seconds both reported the removed test in source and list. The complete records matched.
Each pair used a cold head first and a warm head second. These times measure deadline behavior only.

Other built-in work can still block until it returns. A full-tier check without a configured limit has no step deadline.
See [OQ-012](../../owner-queue.md#open) before changing defaults.

**Late exit.** In an isolated Linux container, have the lister close both pipes.
Leave a worker in its group holding a lock. Pause the verifier until after the deadline and the lister's exit.
At `5076905` the timeout left the lock held. Checking expiry before reaping the leader released the lock.
A separate checkout hook held the checkout past one second. The first report blamed a base list that never started.
Checking the deadline before timing a phase left only head, checkout and cleanup times.
Run `cargo test --locked --offline --lib expired_` on Linux to check both conditions.

### Which units used the fast tier?

The runner at `b36ec06` counted one limit per definition. It printed a timeout for each waiting step.
Use `timing.json` for elapsed time. The sum of configured limits can exceed the deadline even on a short run.

| Trial | Before | After |
| --- | --- | --- |
| Two units at 300 s each | No warning | 600 s warning |
| Edit one unit | No warning | No warning |
| 50 units at 30 s each | No warning | 1,500 s warning |
| Tier expired before a program and a built-in check | Two timeouts | Two failures marked `not started` |
| Add the warning to a full failure report | 41 lines | 40 lines |

On macOS, expand the monorepo test project to 50 units. Use one folder per unit with its own source file.
Run `harness verify fast` with no snapshot. Repeat in a new copy with a file named `broken` in each unit.
Both runners recorded 50 distinct unit times per run and all 50 failures in `failures.json` on the second run.
This tests selection and reporting. It does not measure compiler speed.

In `runner/`, use `cargo test --locked --offline --test monorepo --test fast_budget`.
Run `cargo test --locked --offline --lib commands::verify::tests` for the expired tier and output limits.

Two more trials at `f364149` printed 41 lines. A Codex setting added a note before the warning.
A branch-only CI run added its reason after the warning. Each now fits 40 lines.
The CI case keeps all 36 fixes and the log path. Run `cargo test --locked --offline --test ci_base branch_reason_and_budget`.

At `08aa2a3`, a passing base and 32 branch findings took 41 lines together.
Two full failure reports took 81 lines. Reserve the branch header and share space between passes.
Keep the verdict lines and log paths. A trial with nine failures per pass exposed a missing base heading
when individual fixes took priority. Keep complete rows where possible. The saved records stay intact.
Run `cargo test --locked --offline --test ci_base budget` and `cargo test --locked --offline --lib two_dense_reports`.

At `d309fa5`, a tool line that began with `log:` displaced the real path.
The runner now indents tool lines that resemble a fix or log marker. When combining older output,
it checks the step name and the run folder in the summary. Run `cargo test --locked --offline --lib tail_cannot`.

### Can a unit path hide a failure?

At `386d416`, the runner expanded a unit path twice. It removed the literal folder name
`{diff_file}` and passed a broken unit. It also replaced `{path}` inside a unit name.
Expand the configured arguments once. Check the broken unit and then repair it.
Repeat with `{packages}` and `{core_packages}`. Only the broken unit must fail.

In `runner/`, run `cargo test --locked --offline --test monorepo unit_paths_are_data`.
Run `cargo test --locked --offline --lib commands::verify::tests` for names and filters.

| Units | Copy all names and folders per unit | Borrow names and index folders once |
| ---: | ---: | ---: |
| 100 | 2.65 ms | 0.26 ms |
| 500 | 48.58 ms | 1.19 ms |
| 1,000 | 190.16 ms | 2.48 ms |

These are local medians for command planning only. Use a macOS debug build and one changed-unit step.
Set its arguments to `--input` and `{packages}`. Set `package_arg` to `["{path}"]`.
Use units named `unit0` onwards in `packages/<name>`. Time `per_unit::split` on the old version.
It already produces arguments. On the new version, include the folder index and each call to
`Invocation::arguments`. Exclude process launch and the old second pass.
Check each ID and argument after timing. Take three samples per size per process.
Run old, new, new, old twice. This gives 12 samples per size and version.

At `2cd7d16` the runner still removed a path named `--locked` from a Cargo command
in a project without a lockfile. Check the configured Cargo flags before inserting the paths.
Keep all arguments after `--`. On Unix run `cargo test --locked --offline --test monorepo cargo_removes`.

### Can an upgrade replace a pending copy?

At `b503a77`, change only a check in an installed pack. Keep the template version.
The preview reported `up to date`. Applying the plan replaced a pending edit.

| Trial | Expected result |
| --- | --- |
| New pack defaults, different local file | Exit 1. Name the proposed copy. Keep the local file. |
| New defaults already on disk | Exit 1. Update only the recorded digest on apply. |
| Existing copy with different bytes | Keep it. Name the conflict and give the recovery step. |
| Link to identical bytes | Leave the link and its target intact. |
| Repeat after success | Keep identical copies. A pending copy alone still permits exit 0. |

Run `cargo test --locked --offline --lib commands::upgrade::tests::preflight` in `runner/`.
Check the conflict before template writes. Retry after moving the pending file aside.
The upgrade has separate phases. A migration or pack addition can already have run.
A later sync error does not roll back earlier work. Use an isolated checkout with one writer.

### Can the default packages hide a generated test?

Yes. At `5570a3b`, nextest listed only the default packages. The full test run selected the workspace.
The two commands could also build a shared dependency with different features.

Use nextest 0.9.152 and two packages. Put a macro in the second package that generates two tests.
Remove one call. Run `harness verify full --ci --step test-integrity` against the previous commit.
Read the findings even if the command passes. Restore the call and repeat.
In a separate trial, rename an ordinary test in the first package. Keep its body and use the same old name as the generated test.
Remove the generated test in the second package. Expect one finding against the second manifest.

| Layout | Removal before → after | With rename before → after | Repair after |
| --- | --- | --- | --- |
| Root package | Miss → found | Miss → found | Clear |
| Virtual workspace with only the first default | Miss → found | Miss → found | Clear |
| Virtual workspace with both defaults | Found → found | Miss → found | Clear |

Linux and macOS ARM64 gave the same results. A separate `accept M0` test wrote a marker in the second package.
Only the last layout produced the marker before the fix. All three did after it.

For the build trial, give both packages a local dependency outside the workspace.
Enable an extra feature only from the second package. Start each pair with an empty target folder.
List tests, then run `cargo nextest run --locked --profile default --retries 0 --no-tests=fail --workspace`.
Count rustc calls with `--emit` for the three crates. Run default, workspace, workspace, default.

| List scope | Calls to list | Calls to run | Linux seconds per pair | macOS seconds per pair |
| --- | ---: | ---: | --- | --- |
| Default | 3 | 5 | 0.424, 0.429 | 1.450, 1.435 |
| Workspace | 5 | 0 | 0.290, 0.289 | 1.135, 1.079 |

Both tests passed in every pair. Times include a Python compiler wrapper. They exclude the base checkout and build.
A wider base list can take longer. A member that fails to build now surfaces during discovery.
Ambiguous moves can produce extra reports. Review them. The check still treats the same name in another binary of one package as present.

### Can a fresh target still run the old test?

Yes. Cargo can keep intermediate files in a separate folder.
On Linux and macOS ARM64 with Rust 1.100.0, I changed an assertion and restored the file time.
The file size stayed the same. I ran `harness verify fast --all-units` after each change.

| Folders on the broken revision | At `2994db7` | With R-199 |
| --- | --- | --- |
| New target only | Missed | Missed |
| New target and intermediate folders | Missed | Detected |
| Direct Cargo test with both new folders | Detected | Detected |

Build the debug runner. Run `python3 -B tools/probe_cargo_paths.py -k restored_edit` with Rust 1.100.0.
The trial checks the original pass, the failed assertion and both tests after repair.
It sets `CARGO_TARGET_DIR` and `CARGO_BUILD_BUILD_DIR` to new paths for the edit and again for the repair.
The manual repeat with `CARGO_BUILD_TARGET_DIR` in place of `CARGO_TARGET_DIR` gave the same verdicts.

These settings affect program steps. Check project overrides. Use separate folders per checkout and job.
The runner cannot tell whether an existing build is fresh. Keep the independent Cargo check after a restore.

### Can Linux use pinned tool releases?

Yes, in a local container. The [setup](../../guide/ci-tools.md#use-publisher-releases-on-linux) is optional.
I used Linux ARM64, Rust 1.100.0, Python 3.11 and a release build of `7b914be`.
I set the four project hashes for the worker CPU. Each trial started with no installed tools. It included `harness tools install --skip-scheduled`.

| Five trials per route | Median | Range |
| --- | ---: | ---: |
| Public downloads | 1.011 s | 0.871 to 1.156 s |
| Local archives | 0.393 s | 0.389 to 0.402 s |

Run the download trials first. Use a fresh checkout per trial. For the second group, put the same archives in a read-only folder.
Require three verified tools and one scheduled skip. Repeat with `GITHUB_JOB=scheduled` and the full installer. Require all four tools.
Both workflows placed the setup before the installer after the setting landed on the default branch.

With the network off, the old route stopped at the registry lookup.
I changed one archive at a time and supplied a matching checksum file. Each trial kept two tools.
The installer tried the missing tool and failed with exit 4. A cache miss cannot pass a gate.

| Offline check | Planted failure | Repair |
| --- | --- | --- |
| cargo-deny | Reject the package license. Then ban the package by name. | Allow its license and remove the test ban. |
| nextest and llvm-cov | Return 2 from a function whose test expects 1. Both commands reported the failed assertion. | Return 1. Both passed. |
| Lychee | Link to a missing local file. | Remove the broken link. |

These fault trials used a debug runner and a temporary package. The x64 binaries passed version probes under emulation.
Repeat on native x64 with the full project. Download times depend on the network.
The measurements exclude queueing, runner setup and project checks.

### Can listing tests replace the PR binary?

Yes. On Linux ARM64, Rust 1.100.0 and nextest 0.9.152, both lists showed the correct names.
The next run used the passing base binary in five cases. No file time was changed by hand.

| Cargo folders shared across revisions | `10c6269` | Isolated base |
| --- | --- | --- |
| Target only, with each of the two environment names | Both missed the fault | Both detected it |
| Intermediate only, or both folders | Both missed the fault | Both detected it |
| Both paths set in `.cargo/config.toml` | Missed the fault | Detected it |
| Default paths | Detected it | Detected it |

1. In a disposable two-member workspace, commit a passing test generated by a macro.
   Set `origin/main` to that commit. Replace the test with a failing test of a different name.
2. Set `CARGO_TARGET_DIR` to one absolute path for both revisions.
   Run `GITHUB_EVENT_NAME=push harness verify full --ci --step test-integrity`.
   Confirm the removal in the report. Run `cargo nextest run --locked --workspace` in the head.
3. Check the test name and exit code. The fault must give 100. Repair the test and require 0.
   All repairs passed. Repeat with new workspaces for the other rows.
   Use `CARGO_BUILD_TARGET_DIR` for the target alias and `CARGO_BUILD_BUILD_DIR` for intermediate files.

The base list now creates its own folder. If the path exists, discovery stops and cleanup runs.
Keep separate folders for concurrent jobs. This change cannot repair a stale head build from an earlier job.

### Can the base runner build faster with private output?

Yes, on one Linux ARM64 host. Rust 1.100.0, five CPUs, offline dependencies.
A fixed `build.build-dir` in Cargo home put base output in the shared folder at `904c90f`.
The original test still caught the fault. The new runner keeps the registry and separates the outputs.

| Base build in seconds | Valid commit | Bad commit |
| --- | ---: | ---: |
| `release` | 33.0 | 34.6 |
| `harness-ci` | 13.7 | 12.2 |

Repeat the [two-build trial](../../research/measurement/2026-12-13-ci-builds.md#repeat-the-short-comparison).
Use the same installed branch runner for all four runs. Set one absolute intermediate path in Cargo home.
For the control, omit `[profile.harness-ci]` from the base runner manifest. For the trial, use the shipped manifest.
Run the control, the two trials and the control again. Alternate valid and invalid commit headers.

All four runs compiled the library, both binaries, regex and serde_json under the base worktree.
The compiler traces showed level 3 for the controls and level 0 for the trials.
Both invalid headers failed the base check. Both valid headers passed. Each worktree was removed.
The branch install took 34.01 seconds once. README edits excluded the Rust suite.
The host also ran other tasks. These results cannot predict total job time.
The [next PR](https://github.com/malivix/agent-harness-template/actions/runs/49186041132) used `harness-ci` for both base builds.
Fast took 19.9 s and full took 13.1 s for this step. Installing the branch runner still took 57 s and 37 s.

### Can the branch install use the same profile?

Repeat the Linux trial at `1815b67` with the original manifest for both builds.
Clear the installed binaries and both build folders between runs. Run `cargo install --locked --path runner` for the control.
Add `--profile harness-ci` for the trial. Run the installed `harness tools install --skip-scheduled` before verification.

| Order | Branch profile | Commit | Install (s) | Fast CI (s) |
| --- | --- | --- | ---: | ---: |
| 1 | release | Lowercase passed | 21.85 | 9.34 |
| 2 | harness-ci | Uppercase failed | 9.11 | 9.58 |
| 3 | harness-ci | Lowercase passed | 9.37 | 10.16 |
| 4 | release | Uppercase failed | 24.63 | 8.67 |

Each fast run included a fresh base build with `harness-ci`. Compiler traces for the same five targets confirmed the profiles.
The base rejected both bad summaries. Each branch reported four passes and three skips for the README edit.
The installed harness grew from 11.0 to 27.1 MB. These times exclude downloads and tool setup.
A job that runs the binary many times can lose the build savings.

**Rollout.** Use the [two pull requests](../../guide/README.md#5-the-owners-job) in R-80.
In a clean copy the first change held the command at its previous value.
After that setting became the base, `generated-drift` reported both workflows.
Run `harness sync` and compare the files. Only four install lines should change.
Run `actionlint` and `harness sync --check`. Repeat the hosted check with a runner change to include the Rust suite.

### Can a clean sync keep an older runner?

Yes. At `e05dc15`, point the local `origin/HEAD` at a branch from before the pin change.
The files matched the old settings. The upgrade preview reported `up to date`.
Repeat the regression tests from `runner/` on the revised branch.

```sh
cargo test --locked --offline --lib upgrade_reports_held
cargo test --locked --offline --test first_run sync_can_fail
```

| Local state | Upgrade and sync | Exit from `sync --check --fail-held` |
| --- | --- | ---: |
| Older base, matching files | List the held keys. Keep the old workflow. | 1 |
| New base, old workflow | Sync reports file differences. | 1 |
| New base after sync | No held keys or file differences. | 0 |

In two local macOS copies, three previews per case took a median 177–188 ms before and 256–274 ms after the change.
Both copies kept all 867 files unchanged. Only the older base held two keys.
The check uses local Git data. Confirm the default branch and the actual runner revision in CI separately.

### Can a cache hit change a native object?

Yes. Run the [two commands](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#check-a-native-compiler-cache) twice on each ARM64 worker.
Use `g++` on Linux and `clang++` on macOS. Run `python3 -B -m unittest tools.test_probe_native_cache` to check the evidence rules.

| Worker | sccache | Direct on, mismatches per run | Direct off, mismatches per run |
| --- | --- | ---: | ---: |
| Debian 12, GCC 12 | 0.21.0 | 5/8 | 0/8 |
| macOS, Clang 23.1.1 | 0.10.0 | 5/8 | 0/8 |

The source and header stored their names with `__FILE__`. In two folders, compile the same source by absolute path,
then twice by relative path. Change a header value without changing the file size or modification time.
Repeat both paths. Compare the bytes with an uncached compile each time.

With direct mode on, both relative calls in each folder differed. The absolute call after the edit differed too.
Both modes hit on the repeat in each folder. Both detected the planted error.
The probe cannot qualify a shared cache, a Rust build or a different compiler.

### Can CI reuse an installed runner?

Yes, in an offline Linux ARM64 trial with four CPUs, Rust 1.100.1 and Python 3.11.
The worker held two different builds of version 0.1.0. Only the reviewed build had a matching digest.
A fresh build of that image took 38.3 seconds.

| Input | Install time, including local clone | Next step |
| --- | ---: | --- |
| Older binary | 29.581 s | Rebuilt from source. Valid commit passed. |
| Reviewed binary, five jobs | 0.126–0.160 s, median 0.131 s | All five valid commits passed. |
| Reviewed binary, invalid header | 0.128 s | The commit check failed. |
| Older binary and Cargo exit 33 | Unmeasured | Install failed. No path published. |

Repeat the [image setup](../../guide/ci-tools.md#reuse-the-installed-runner) with a core project.
Use a local SHA-256 template clone. Check both workflows with actionlint.
Run the generated install line in Bash with a fresh job folder each time.
Put the older binary first on PATH. Set shared Cargo output paths and check that they stay unused.
Prepend the one folder from `GITHUB_PATH`. Compare the executable bytes.
Run `harness verify fast --ci --step commits` on a simulated pull request.
Change a lowercase summary to one with an uppercase first word.

An empty executable returned success in Bash. The helper now rejects empty and text files.
Run `python3 -B -m unittest tools.test_ci_runner` and `cargo test --locked --offline --lib only_a_commit_pin` in the repository and runner folders respectively.
The trial excludes remote transfers and hosted image setup. Repeat on the adopter's workers.

### Can steps share a tool version check?

Yes, within one verify run. The two-step CLI test counted two probes before the change and one after it.
Both commands ran. A bad second command failed. A new pin stopped the next run with exit 4 before either command ran.
A synthetic parent token reached the old version and doctor probes. Neither saw it after the fix.
With two keys, the second pin failed before any gate ran. Using one result for all keys missed this failure.
See the [deadline trial](#can-a-version-command-block-verification) for stalled commands. A local override can still report a different copy from the one on the step path.

| Steps | Median at `733f574` | Median with R-211 |
| ---: | ---: | ---: |
| 1 | 46 ms | 42 ms |
| 64 | 992 ms | 926 ms |

Use offline Linux ARM64, four CPUs, Rust 1.100.1 and release builds.
In a core project, install the pinned Linux release of cargo-nextest 0.9.152.
Run `CI=true harness verify fast` with one then 64 program steps.
Each step names the same tool and runs `cargo-nextest --version` with the exit-code parser.
Alternate the build order over five pairs per size. Check each step ID in the record.
Both builds also caught an invalid flag on step 64. That single pair took 1.03 and 1.43 seconds.
These times include three core checks. They exclude installation and real test workloads.
Run `cargo test --locked --offline --test no_vcs version_probe` in the runner folder for the CLI tests.

### Can a version command block verification?

At `1a362c6`, a command printed the correct version and exited. A worker held the pipe and a build lock.
The gate ran after the test guard released the worker at eight seconds. The configured step limit was one second.

| Fault | Result with R-212 |
| --- | --- |
| Open pipe after exit in CI | Exit 4. Lock free. No gate ran. Repair passed. |
| Fast deadline expired before local fallback | Exit 4. Removing the deadline accepted the global copy. |
| Both pipes closed, process still running | Exit 4 in 1.025–1.029 s across fast, full and scheduled. Repair passed. |
| 128 MiB plus one byte on stdout | Exit 4 before the gate. |

Run these commands in `runner/` on Linux or macOS.

```sh
cargo test --locked --offline --test ci_base ci_version_probe
cargo test --locked --offline --lib expired_
cargo test --locked --offline --test ci_base inventory_timeout
```

For the last two faults use an offline Linux ARM64 folder, Rust 1.100.1 and a one-second program step.
Write the correct version on stderr. Close both streams and wait three seconds, or send excess output.
Use a marker to detect gate execution. Repeat with the version alone.
Across 13 alternating pairs of healthy fast runs the medians were 27.68 ms before and 25.20 ms after.
This small test cannot establish a speed gain. See the [setup trial](#can-a-setup-probe-block-ci) for installation and doctor.

**Late parsing.** In a debug build at `206e0a5`, print 8 MiB of spaces on stdout and a valid version on stderr.
Verification passed after 1.25 seconds. With the parser fix, 2 MiB passed in 0.30 seconds.
The 8 and 32 MiB trials stopped at 1.01 seconds with exit 4. The 8 MiB outcome varied across runs.
Check elapsed time during parsing and before accepting any result. One long token can delay the next clock check.

### Can a setup probe block CI?

At `d51af99`, both `tools install --skip-scheduled` and `doctor --quiet` passed after eight seconds.
A version worker held a build lock and a pipe. The step allowed one second.
Run `cargo test --locked --offline --test install_tier stalled_probe` in `runner/`.
With R-213 both commands returned 4, released the lock and passed after repair on macOS and Linux.
At `7eba94f`, unattended init left the worker running and gave no recovery steps.
The lock file already existed. After repair, follow the message and run the installer and doctor.
All three cases passed on macOS and Linux. Three Linux repeats took 1.21 to 1.23 seconds each.

| Offline Linux ARM64 trial | Result with R-213 |
| --- | --- |
| New binary, one second | Exit 4 in 1.14 s. No hash record. |
| Same binary, full tier, four seconds | Passed in 2.06 s. Record written. |
| Cached binary, fast tier or doctor | Exit 4 in 1.12 to 1.14 s. Record unchanged. |
| Doctor command with 128 MiB plus one byte on stderr | Exit 4. The control reported success. |

Use Rust 1.100.1 debug builds, four CPUs and `GITHUB_ACTIONS=true`.
Replace curl with a local copy of a pinned script. Print the version on stderr.
Close both streams and wait two seconds. Set fast and full limits as above.
The control wrote a record after 2.05 seconds on a fresh install.
For the output trial, print a good first line and send the excess bytes to stderr.

For healthy scripts, alternate 13 pairs of cached installs with `--skip-scheduled`.
Median time rose from 17.94 to 23.91 ms for one key and from 174.78 to 195.05 ms for 16 keys.
This trial excludes network and package builds. Each probe has its own clock.

### Can a binary change without a version change?

Yes. At `f82ea1e`, install, doctor and verification accepted A after the project pinned B.
A had a matching local record. Both files reported version 1.2.3.
One check before the version command still let a replacement run the gate.

| Offline Linux ARM64 trial | Result with R-214 |
| --- | --- |
| Pin B and keep A | Doctor and verification returned 4 before A ran. Install ran only B and recorded its digest. |
| Bad download or replacement during a fresh install | Exit 4. No new record. |
| Replace the file during a cached version check | All three commands returned 4. The replacement never ran. |
| Two-second hash command, one-second step | Exit 4 in 1.02 to 1.13 s. No version command ran. |
| Synthetic parent token | Two hash helpers saw it on a fresh install before the change. None saw it after. |

Run these commands in `runner/` on Linux or macOS.

```sh
cargo test --locked --offline --lib --test no_vcs binary_digest_change
cargo test --locked --offline --lib hash_command_preserves
cargo test --locked --offline --lib expired_digest
cargo test --locked --offline --test install_tier
```

For the CLI trial, use four CPUs, Rust 1.100.1 debug builds and a folder without Git.
Set `GITHUB_ACTIONS=true`. Use a one-second lint step. Pin a shell script with a URL and SHA-256.
Replace curl with a local copy. Record each invocation in the fixture.
For the replacement case, rename a second script over the first from its version command.
For the timeout case, delay the system hash helper. Check the record against Python hashlib.

| Median of nine alternating pairs, 8 MiB script | Control | R-214 |
| --- | ---: | ---: |
| Cached install with `--skip-scheduled` | 68 ms | 111 ms |
| Doctor | 35 ms | 126 ms |
| `verify fast --step lint` | 89 ms | 181 ms |

Use a valid script with an 8 MiB comment for the timing pairs.
These are local costs for one direct binary. They exclude downloads and production workloads.
A later write can still change the executable. Use a private worker with a trusted system path.

**Late hash.** At `8d69591`, the installer accepted a cached file after the one-second limit.
Print the correct digest, a space and 64 MiB of zero bytes from the second hash command.
The full install took 1.692 s. Reading the first field before joining the other fields cut this case to 0.076 s.
The parser also checks the deadline before it accepts a digest. A test with an expired clock rejected valid bytes.

**Can system tools reduce this cost?** A separate trial compared one hash per call.
Use a 32 MiB file plus one byte on ARM64. Change the first byte before each pair.
Compare every result with Python hashlib. Alternate order for seven pairs and report medians.
Reject a missing file. Both tools passed these checks.

| Host | `shasum -a 256` | `openssl dgst -sha256 -r` |
| --- | ---: | ---: |
| Linux, OpenSSL 3.0.22 | 154 ms | 30 ms |
| macOS, LibreSSL 3.3.6 | 307 ms | 34 ms |

Both systems had the commands in `/usr/bin`. These timings exclude the runner and use warm files.
Keep the existing helper. Check other worker images, failure behavior and the full CLI before proposing a change.

### Can an installer client stall?

At `7385fb9`, a one-second lint limit allowed a two-second download, registry lookup or build.
These phases had no installer deadline. A synthetic `GH_TOKEN` reached curl, Cargo, Go, npm, uv and pipx.
The trial set it on the parent. It shows no real credential exposure.

| Offline Linux ARM64 case | R-215 result |
| --- | --- |
| Two-second delay in each phase separately, one-second install limit | Exit 4 in 1.14–1.16 s including cleanup. No record. |
| Registry and build each take 0.65 s, same limit | Exit 4 during the build. |
| Two-second build, three-second install limit, one-second lint | Installed the correct bytes in 2.04 s. |
| Five package managers return 33 | All reported 33 and returned 4. No record. None of the six clients saw the marker. |

Run `cargo test --locked --offline --test install_tier` in `runner/` on Linux or macOS.
The download closes both pipes and holds a lock. A package worker keeps the pipes after its parent exits.
Each test checks the lock and partial files before releasing the worker.
At `40fb018`, a failed rename left an executable partial file. Another test found a missing cleanup error.
Check both paths with a directory in the way. Check stderr separately for package progress.

For the timings, use four CPUs, Rust 1.100.1 and a debug runner with no terminal or network.
Use a folder project and a fake tool at version 1.2.3. Replace curl and the package managers on PATH with scripts.
Return the pinned source from the registry. Copy the script for a successful build or download.
Use `tools install --skip-scheduled --timeout-s 1`. Omit the timeout option for the control.
Check the recorded digest against Python hashlib. Clear the tool scripts and markers before each manager.
These single trials exclude remote transfers and real package compilation. The job still needs a total limit.

**Open risk.** A separate macOS test failed once at `40fb018` during the full runner suite.
The next step could not take the lock after a test moved to a separate process group.
Four focused repeats passed. The cause remains open. See the [separate group trial](#can-a-test-outlive-nextest).

### Can jobs share a Cargo folder?

At `dc3ca87` the generated commit install wrote the runner and a test helper into the shared install folder.
With R-216, each job built only the runner under its own temporary folder. Both jobs kept all gates.

| Offline Linux ARM64 trial | Old command | Pinned script |
| --- | ---: | ---: |
| Install from the same source, one run each | 49.95 s | 13.22 s |
| Binary size, decimal | 11.1 MB | 27.4 MB |
| Check 1,247 files, four alternating pairs, median | 163 ms | 224 ms |
| Break the last link | One failure | One failure |

Use four CPUs, Rust 1.100.1, cached dependencies and a local SHA-256 clone.
Generate both workflows for a core project with a commit pin. Check them with actionlint.
Run the old and new commands against that pin with empty build and install folders.
Add 1,200 files in `docs/product`, with ten local links each. Stage the files.
Run `harness verify fast --ci --step links` with the PR base set. Check the records. Break one link and repeat.

| Separate job trials | Result |
| --- | --- |
| Valid worker copy, debug, five fresh jobs | Median 247 ms. Each valid summary passed. |
| Different binary at the same version | Private build in 17.48 s. Valid summary passed. |
| No copy and a mismatched copy, concurrent jobs | Two private paths in 27.13 s. Both rejected the invalid summary. |
| Cargo exits 33, both build routes | One attempt each. No job path published. |

Set `CARGO_TARGET_DIR`, `CARGO_BUILD_BUILD_DIR` and `CARGO_INSTALL_ROOT` to the same unused folder.
Check that it stays absent. Put an older executable first on PATH. Use a separate job folder with spaces per run.
Read the single entry in `GITHUB_PATH`. Prepend it before running the commit check.
Run `cargo test --locked --offline --lib sync::ci` from `runner/` for the regression tests.
These trials exclude network, queue time and hosted timeout enforcement. Measure the complete adopter job.

At `d407426`, a template path with spaces and an apostrophe broke both install commands.
Run the same tests with that path. The clone must select the pinned commit after the branch moves.
Reject option-like values and workflow expressions in the generated clone arguments.
At `e409e79`, a trailing colon and the next space formed a YAML mapping separator. Reject the trailing colon too.

**Tool check.** Repeat the [release trial](#can-linux-use-pinned-tool-releases) with the four x64 archives.
Use an offline Linux ARM64 worker with x64 emulation, native Rust 1.100.1 and its LLVM tools.
Pass `x86_64` to the release helper's `restore` function. Check all four installed hashes.
The normal installer recognized three tools on the PR path and four on the scheduled path.
The same four fault and repair cases passed. This checks tool behavior under emulation.
Native x64 timing and hosted transfer remain open.

### Can a successful install hide a release miss?

Run the [Linux trial](../../guide/ci-tools.md#test-a-fresh-linux-worker) in a disposable worker.
On Linux ARM64 with Rust 1.100.1, four CPUs and no network, use the four catalog archives.
Append one byte to the deny archive in a copy. Repeat with the original folder.

| Input | Observation |
| --- | --- |
| Changed archive | Two staged tools. The checksum step stopped the trial before a source build. |
| Missing hash record | The first probe reached the registry. The revised probe stopped before installation. |
| Installer that exits zero without checking tools | The first probe passed. The revised probe rejected the empty report. |
| Original archives | Three tools for PRs and four for scheduled work. All hashes matched before and after installation. |
| Wrong sample return value | Both nextest and coverage reported the test message. The repair passed with all lines covered. |
| Empty license list, then a banned crate | Two distinct policy errors. Both repairs passed. |
| Broken link | Lychee reported a missing file. The repaired link passed offline. |

The [first hosted Linux x64 run](https://github.com/malivix/agent-harness-template/actions/runs/49246895177) built the runner in 13.84 s.
PR staging took 0.627 s. Installation took 0.212 s. The log listed all three expected versions and the Lychee skip.
That run preceded the record and report checks. Repeat with the revised probe.

The probe runs the tools directly on synthetic inputs. It cannot establish the duration or correctness of an adopter's complete gates.

### Can short commands finish sooner?

At `4d58e0e`, a child that exited after 1 ms could go unnoticed until the first 10 ms wait ended.
Use a simulated clock with a 5 ms deadline. The old loop reported expiry. The new loop observed exit at 1 ms.
It left the child for cleanup at expiry. Removing the cap on the final wait failed the 3 ms case.

Run `cargo test --locked --offline --lib child::tests` in `runner/`.
Repeat with `--test ci_base --test install_tier timeout` in place of `--lib child::tests`.
After restoring the capped wait with its old file time, Linux Cargo reused the failing test binary.
Use fresh target and intermediate folders for both builds. See the [restored edit trial](#can-all-units-pass-with-an-old-test-binary).

Run `python3 -B tools/probe_units.py --binary PATH --units 128 --files 32` with both debug builds.
Alternate order over five pairs. Use two pairs at 512 units with one file each.
The table gives median seconds for a shared edit with a fault in the last unit.

| ARM64 host | Units | Old | New |
| --- | ---: | ---: | ---: |
| Linux, four CPUs | 128 | 1.72 | 0.52 |
| Linux, four CPUs | 512 | 6.41 | 1.67 |
| macOS | 128 | 2.02 | 1.26 |
| macOS | 512 | 7.63 | 4.50 |

Both versions selected the same units, identified the fault and kept the successful snapshot.
One macOS pair at 128 units took 2.02 s before and 2.20 s after the change.
The programs check a file and print a path. Measure long builds separately.

**Deadline repeat.** The table above measures the first change. Review found that the status call itself could use the final millisecond.
A simulated clock reproduced an extra pause. Recheck the time before sleeping. Keep the test before each attempt to reap.

With both changes, repeat three pairs at 128 units. Linux medians were 1.80 and 0.60 s.
On a busy Mac, they were 2.99 and 3.17 s. A second macOS set after the Linux trials gave 2.44 and 2.75 s.
The macOS results varied with load. The trials cannot establish a speedup for every worker.

**Late wake.** A simulated 8 ms delay on the first wake pushed the next check to 12 ms.
Count time from the start of polling. Skip missed checks. The repeat checked at 10 ms.

### Can a review comment replace required checks?

GitHub can cancel work in the same [concurrency group](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency).
At `0c46dd0`, a submitted review used the PR group. A dismissal had no trigger.
Only a [submitted review](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request_review) with state `commented` can skip work now.

Run `cargo test --locked --offline --lib sync::ci` and `cargo test --locked --offline --lib protected_diff` in `runner/`.
Run `actionlint .github/workflows/ci.yml` at the root.

For the [hosted trial](https://github.com/malivix/agent-harness-template/actions/runs/49251036135), use a disposable push workflow.
Substitute synthetic event fields with `fromJSON` in the job name and condition. Use unique probe names.
Check the returned job names, conclusions and worker IDs.

| Input | Observation |
| --- | --- |
| Submitted `COMMENTED` | Both the worker and the final job with `always()` skipped. Neither had a worker or the normal check name. GitHub displayed literal expressions. |
| Approval, request for changes, missing state | All three workers ran with their normal names. |
| Dismissal with comment state | The worker ran with its normal name. |

This trial did not send reviews or test branch rules. On a team PR, check for cancellation during a comment.
After a dismissal, confirm that both tiers run and the approval result reflects the change.

### Can separate jobs use the same build path?

Yes, if each job creates a private folder. Use a disposable worker for each job.
Run `cargo test --locked --offline --lib sync::ci` in `runner/`. Check both generated workflows with Actionlint.

**Install trial.** Use Linux ARM64, four CPUs, Rust 1.100.1, sccache 0.21.0 and an offline Cargo registry.
Use a local SHA-256 clone. Generate all five installs with the same commit pin.
For the control, use the random folder command from `1b36f30`. Keep the source identical.
Time the generated command from clone to path publication. Exclude cache server startup and verification.

1. Install without a wrapper. Save the binary SHA-256. Set `RUSTC_WRAPPER` to sccache for the other installs.
2. Fill a local S3 test store with one install. Start a new server and recreate the job folder for each run.
3. Switch to read-only access. Delay each response by 50 ms. Alternate the order over three pairs.
4. Compare the binary with the control. Run `harness verify fast --ci --step commits` on a valid commit.

| Path | Rust hits / misses | Seconds | Median | GET body, MB |
| --- | --- | --- | ---: | ---: |
| Random | 24 / 12 | 10.617, 11.165, 12.419 | 11.165 | 18.82 |
| Stable | 36 / 0 | 4.235, 4.303, 4.143 | 4.235 | 36.31 |

The uncached install took 10.824 s. The fill took 11.432 s without delay.
Each warm run issued 40 GETs. All six binaries matched. All six checks passed.
The stable path saved 6.93 s at the median but transferred 17.50 MB more per job.
A slow link can remove that gain. This loopback trial excludes TLS, a real R2 service and queue time.
See the [trial guide](../../guide/ci-tools.md#check-a-rust-compiler-cache).

**Failure tests.** In a separate build, replace the first line of `runner/src/lib.rs` with a padded `compile_error!`.
Preserve size and modification time. The stable path gave 35 hits, the expected compiler error and no binary.
The first repair log kept only 14 hash digits. On repeat, compare every byte with an uncached control.
The repaired binary matched with 36 hits.

On Linux and macOS, run just the private install fragment 64 times with 12 workers and one temporary parent.
Use a stub that writes the job number as the executable. Each job got its own marker and private folder.
Only one got the stable name. Exit 33 published no path. The full jobs still require isolated checkout folders.

Repeat the full install with a marker in the reserved folder. It used a random path and left the marker alone.
With the stable path free, a repeat hit 36 entries and rejected the commit `docs: Invalid first word`.

**Slow transfer.** In another run, queue response bodies in 64 KiB blocks.
Before each block, wait for the block size divided by the simulated rate.
Keep the 50 ms delay. Check the same invalid commit. Compare each binary with the uncached build.

| Simulated MB/s | Random, s | Stable, s |
| ---: | ---: | ---: |
| 25 | Unmeasured | 5.302 |
| 5 | 14.381 | 11.155 |
| 2 | 18.965 | 21.640 |

Each cell is one observation. The initial uncached install took 13.246 s.
At 2 MB/s even 36 hits lost time. Check actual transfer costs before enabling a cache.
After eviction all 40 reads missed. The rebuilt binary matched and rejected the invalid commit.

**Test review.** The collision test initially passed on the random-only installer.
First check the reservation and its permissions. Then move it aside and insert a symlink.
The revised test failed on the old command and on a change from `mkdir` to `mkdir -p`.

### Can CI restore a compressed runner?

Use the [archive setup](../../guide/ci-tools.md#restore-a-compressed-runner) with a disposable Linux ARM64 worker,
four CPUs, Rust 1.100.1, Python 3.11 and an offline Cargo registry.
Use a local SHA-256 clone. Build with `runner/ci-install.sh`. The 27.41 MB executable compressed to 7.74 MB at level 1.

Run `python3 -B -m unittest tools.test_ci_runner tools.test_ci_releases` at the root.
Run `cargo test --locked --offline --lib sync::ci` in `runner/`.
Before the base update, `sync --check --fail-held` reported both settings for each source.
After the base update, check all five generated commands and both workflows with Actionlint.

Time the generated command from clone to path publication. Give each run a fresh job folder.
For GitHub mode, put a test client first on PATH. Supply the gzip bytes on stdout.
Check the published executable against the original. Require a failed commit check on `docs: Invalid first word`.

| Input | Observation |
| --- | --- |
| Local archive, three runs | Identical copies. Median 0.172 s. |
| Test client, three runs | Identical copies. Median 0.181 s. |
| Added byte, missing file, client exit 22 | Rebuilt from source in 9.88, 12.26 and 12.69 s. |
| Client sleeps for 45 s | Download stopped at the 15 s limit. Source build and download took 25.88 s together. |
| Missing file and Cargo exit 33 | No job path published. |

On repeat, record both start times with a monotonic clock. Cargo started 15.03 s after the client.
The command finished in 34.26 s. Every installed runner rejected the invalid commit.
These measurements exclude real network and release service time.
The hosted trial uses a local archive. It cannot verify publisher identity or availability.

**Memory.** The first helper expanded the entire image before writing it. A 128 MiB sample with an ELF header
failed under a 64 MiB process address limit. After streaming, the same sample passed.
One extra output byte and a compressed file over 16 MiB both failed with matching pins.
Apply the limit to the Python helper only. Never run the synthetic image.

## Can an open pipe hide a read error?

Run `cargo test --locked --offline --test install_tier registry_overflow` in `runner/`.
The fake registry sends a valid reply. A worker holds stdout and a lock.
The client writes 128 MiB plus one byte to stderr.
On `6d26b95` both hosts reported a timeout. With R-222 both reported the limit,
released the lock and kept Cargo from starting.

For timing, use a six-second sleeper to hold stdout and `tools install --timeout-s 3`.
These are medians of three local failure runs on ARM64 with debug binaries.

| Host | Before | R-222 |
| --- | ---: | ---: |
| Linux container | 3.120 s | 0.169 s |
| macOS | 3.088 s | 0.157 s |

Repeat on Linux with `MALLOC_ARENA_MAX=1` and `prlimit --as=204472320`.
With exactly 128 MiB on stderr, the old reader requested 256 MiB and ran out of memory.
The new reader reached the fake Cargo failure. One extra byte stopped it before Cargo.
This limit applies to each captured stream. It does not bound total process memory.

Both hosts also caught overflow on stdout and a process that slept after closing both streams.
Small valid replies reached Cargo in either closing order.
On macOS the final signal can report that the group may have exited.
These trials do not measure a successful installation.

## Can the runner assign JUnit paths?

Yes, by [request](../../packs.md#isolate-junit-reports). Keep [OQ-010](../../owner-queue.md#open) open for fixed paths.
Build the debug runner with `cargo build --locked --offline` in `runner/`.
From the root run `python3 -B tools/probe_interruption.py --junit` with each option below.
Check both direct and workspace verification. The exporter exits zero in all cases.

| Option | Late pass after a failure | Repair | Probe exit |
| --- | --- | --- | ---: |
| None | Hid the failure | Passed | 1 |
| `--isolate` | Separate fixed path caught the failure | Passed | 0 |
| `--per-run` | Three distinct paths kept the failure | Passed | 0 |

All three results repeated on Linux and macOS ARM64. In a separate run with four concurrent
projects per host, all 24 interrupted retries caught the failure. Each repair passed.
The [unit trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_units.py) used 128 units per host with a shell exporter and one XML file per invocation.
Initial, unchanged, single fault, shared fault and repair produced 128, 0, 1, 128 and 128 files respectively.
Both failures belonged to the last unit. All 385 files per host remained distinct.

On macOS, pytest 9.2.0 and gotestsum built from v1.13.0 each ran one test.
Each produced a pass, a failure and a pass after repair.
These checks do not prove that every expected test ran or that XML contents are original.

## Can nextest reuse the build and isolate the report?

[V: macOS ARM64, synthetic projects] With a fixed filename, a missing write and a real
rewrite can leave identical bytes, length and modification time. Requiring a change
would reject a valid result. Test a new [report store](../../packs.md#isolate-nextest-reports) instead.

Use the [interruption trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_interruption.py) sequence with a synthetic
nextest exporter. Wrap one named case in a timestamped root with `tests="1"`.
Stop the verifier. Release the old worker's passing report after the next worker writes a failure.
Check both saved files, the gate, the finding and the repair. Repeat three times per route.

| Route | Fixed path, failures detected | Separate stores, failures detected |
| --- | ---: | ---: |
| Direct | 0/3 | 3/3 |
| Workspace | 0/3 | 3/3 |

All 12 repairs passed. The [command test](../../../runner/tests/no_vcs.rs) also checks
a missing write, a linked profile folder, a linked file, exit 7 and a failed retry.

For the real exporter, run nextest 0.9.152 through the runner with two Rust tests.
Repeat in a nested crate with an explicit config. The default profile runs both tests.
A custom profile selects one and names the report. Touch a file to make that test fail.
Remove it to repair. Redirect the store, disable XML, then restore the configuration.

| Two repetitions, four combinations each | Expected | Matched |
| --- | --- | ---: |
| Initial and two repaired runs | Pass | 24/24 |
| Planted failure | Fail with the test name | 8/8 |
| Redirected or missing output | UNKNOWN, exit 1 | 16/16 |

Each project kept the executable's name, inode and modification time across 12 commands.
The first probe expected all 12 run folders. The runner [keeps ten](../../../runner/src/verify/logs.rs).
Both complete repetitions checked the retained bytes after every run. The project config
and an earlier fixed report stayed intact. The redirect used a different folder.
These results do not establish that a project override leaves an existing destination intact.

## Can one report hide a failed attempt?

In `runner/`, run `cargo test --locked --offline --lib parsers::`.
The [Surefire format](https://maven.apache.org/surefire/maven-surefire-plugin/examples/rerun-failing-tests.html#output-flaky-re-run-information-in-test-report-xml)
records failures and errors before a successful retry. When all attempts fail, the first failure or error remains.
We tested each marker separately with synthetic XML. We did not run Maven.

On Linux and macOS ARM64, use a shell step that copies one report and exits zero.
Run `harness verify fast --step quick` with a fixed path and again with `{junit}`.

| One test case | Generic parser on `7c0d70e` | R-224 |
| --- | --- | --- |
| No failed attempt | Pass | Pass |
| `failure` or `error` | Fail | Fail |
| `flakyFailure`, `flakyError`, `rerunFailure` or `rerunError` | Pass | Fail |

Each failing case gave one finding. The nextest reader also missed the two retry error markers.
On macOS, pytest and gotestsum each passed, failed on a fault and passed after repair.

For a size check, copy 50,000 cases in one 2.29 MB report to the fixed path.
Alternate debug runners for six pairs on macOS. Median step commands took 294 and 305 ms for a clean report.
With a `flakyError` in the last case, the old runner passed six times. The new runner caught all six.
This reader checks selected elements. It cannot verify the full XML schema or detect omitted attempts.

**Review.** Append a failing suite to a passing one. Repeat with a partial start tag.
The first revision stopped after the pass. On both hosts, each path now gives `UNKNOWN` and exit 1.
Trailing whitespace, a comment and a processing instruction still permit a pass.
A printed failure tag no longer changes the nextest retry message.

## Can a base build stall both passes?

Yes. Projects with a runner crate build the base runner before either pass.
An [installed runner](../../../packs/standards/docs/harness.md#121-merge-base-checks) skips this build.
Run `cargo test --locked --offline --test ci_base base_build_` in `runner/`.
The overflow test gives Cargo a working gate and writes 128 MiB plus one byte to stdout.
At `54dfd1c` the gate ran. R-225 returned exit 4 and removed the worktree.

**Short clock trial.** In disposable copies only, set `FAST_DEADLINE_S` in `runner/src/config/gates.rs` to 1.
Build both debug runners. Use the test's workspace and stub Cargo. Replace the final `head` command.
Give a worker a file lock for 2.2 seconds. Repeat each case on Linux and macOS ARM64.
Use a pull request event with `verify fast --ci --step commits`. Repeat with a full `protected-diff` step.

| Cargo behavior | Before | R-225 |
| --- | --- | --- |
| Exit zero while the worker holds stdout | Both passes ran | Exit 4 before EOF |
| Close both pipes and hold the lock | Both passes ran | Exit 4 after EOF |
| Print a diagnostic and exit 45 | Exit 4 | Exit 4 with the diagnostic |
| Exit zero immediately | Both passes ran | Both passes ran |

All eight late builds stopped before either pass. Each lock was free and each temporary worktree was gone.
The one-second clock excludes Git setup and does not limit cleanup. The shipped limit remains 480 seconds.

**Memory trial.** On Linux set `MALLOC_ARENA_MAX=1` and use `prlimit --as=157286400`.
Print a diagnostic, then 8 MiB of newlines on stderr. Exit 45.
The old reader requested 192 MiB for the lines and left the checkout behind.
The new reader returned the diagnostic and removed the checkout. The capture limit applies to each stream.
It does not cap total memory. The gate process and Git operations still need a job timeout.

**Review.** Delay profile lookup by 1.15 seconds in the Linux trial.
The first revision refused to start Cargo. Starting the clock at launch let both valid builds run.
The elapsed time still includes lookup. For a malformed final line, write 64 KiB of invalid UTF-8,
an escape character and a diagnostic. Check the last 4 KiB before decoding.
The printed diagnostic kept the final text and excluded controls.

## Can two builds use the same temporary folder?

Run `cargo test --locked --offline --test ci_base base_build_` in `runner/`.
At `4c6cf20`, a second job could remove the first job's active `ci-base` worktree.
A separate Git registration disappeared when its volume was unavailable.
A temporary folder alias also let the base build inherit the branch's Cargo settings.
R-226 kept both worktrees and refused the alias, including a missing child path.

**Overlap trial.** Use two copies of the [stub build](#can-a-base-build-stall-both-passes) on Linux and macOS ARM64.
Pause the first after writing the executable. Run the second. Release the first and check both exit codes.

| Setup | Before | R-226 |
| --- | --- | --- |
| Separate temporary parents | Both passed | Both passed |
| One parent, separate clones | Second failed | Both passed |
| One parent, same checkout | First lost its executable | Both passed |

Repeat with 12 clones per host. Give every odd index a planted failure.
Wait for all 12 executables before releasing any. Each host had 12 distinct folders with mode `0700`.
All six faults failed and all six controls passed on each host. No temporary worktree remained.

**Interruption.** Kill the first verifier while its builder waits. Retry before releasing the builder.
Both retries passed. The old executable kept its inode. Each abandoned checkout retained its registration.
Dispose of the worker to recover space. These trials cover the base runner build only.
Keep separate checkouts for test discovery, quality records and other project steps.

**Failed hook.** Make the fixture's post-checkout hook print a diagnostic and exit 1.
At `07c9d06`, Git reported failure after registering the worktree. The nonempty folder remained.
On Linux and macOS, both attempts now returned exit 4 with the diagnostic.
The temporary folder was empty and the original worktree list stayed intact.

## Can one test list delete another?

At `a9216be`, two CI jobs that compared the same commit shared one temporary path.
On Linux and macOS ARM64, the first Rust list lost its input.
The first language list exited zero with a skipped comparison. Both missed the removed test.

In `runner/`, run `cargo test --locked --offline --lib inventory_` and
`cargo test --locked --offline --test ci_base inventory_`.
A fixed path named `base` failed the two-checkout test in a disposable Linux copy.
The revised checks kept the active folder and offline registration.
A failed checkout hook left no additional worktree.

**Overlap trial.** In a disposable clone, use a report row for QM-40.
Run `harness verify full --ci --step test-integrity` on a feature push with a local default branch ref.
Repeat with `test-lists`. Use a stub nextest JSON emitter and a shell lister.
Have each base command save its working path and wait before reading the test names.
Start each job after the previous one saves its path. Release them together.
Remove one base name at the head. For controls, return matching lists.

| Case on each host and lister | R-227 |
| --- | --- |
| Two removals | Both reported. No skips. |
| Eight jobs, alternating removal and control | Four findings, four clean results. Eight distinct folders with mode `0700`. No residue. |
| Kill the first verifier before retry | Retry reported the removal. The original worktree stayed registered. |

Check each job's output and the Git worktree list. Discard the worker after a hard stop.
The trial checks the comparison only. Keep CI jobs in separate checkouts for head builds and result files.

## Can nextest find tests when the source count is zero?

Yes. At `3b30ac3`, CI found a removed macro-generated test but reported zero examined.
Two unchanged generated tests also gave UNKNOWN. The source reader cannot expand macros.

Use a disposable Rust library on Linux and macOS ARM64 with nextest 0.9.152.
Let `macro_rules!` generate two test functions, `kept` and `gone`, at the base.
Run `harness verify full --ci --step test-integrity` for a feature push.
Inspect `quality/test-integrity.json` and `gate.json` in each run archive.
Use a QM-40 report row except for the gate control.

| Head | Before | R-228 |
| --- | --- | --- |
| Both generated tests | UNKNOWN, 0 examined | PASS, 2 examined |
| Keep one | UNKNOWN, 1 finding | PASS, 1 examined, 1 finding |
| One ordinary and one generated on both sides | PASS, 1 examined | PASS, 2 examined |
| Remove both | UNKNOWN, 2 findings | UNKNOWN, 2 findings |
| Keep one, gate row | FAIL, 1 finding | FAIL, 1 finding |

Both hosts gave the same results. Repeat the one-removal report case with three concurrent listings per host.
All six archived the finding and one examined case. No extra worktree remained.
Run `cargo test --locked --offline --lib --test ci_base inventory_count` in `runner/`
for filtered cases, broken source and missing list fields.

The larger head count is a lower bound. Source declarations and selected cases can overlap.
This trial covers CI discovery. Local syntax checks still cannot see tests inside macros.

**Scale check.** Use a stub emitter with 50,000 selected cases at the head.
Add one case at the base. Keep the macro-only source. Alternate four pairs of debug runs.
Check the archived count and the name of the removed case. Both versions kept the finding.
The count moved from zero to 50,000. Median elapsed time moved from 762 to 740 ms on Linux
and from 1,312 to 1,397 ms on macOS. This sample cannot establish a speed change.

## Can a panic path contain an XML tag?

At `30dde61`, nextest 0.9.152 repeated the panic in an attribute and the failure text.
The reader started in the attribute. The reported path included a tag fragment and a thread ID.

On Linux and macOS ARM64, put two macro-generated tests on line 1 of `src/lib.rs`.
Use the Rust pack’s nextest profile. Change one expected sum from 4 to 5.
Run `harness verify full --ci --step test-integrity --step test-all` on a feature push.
Read the archived `quality/test-all.json`. Restore 4 and repeat.

| R-229 on both hosts | Examined | Result |
| --- | ---: | --- |
| Wrong sum | 2 | Exit 1. One QM-38 finding at `src/lib.rs`, line 1, with the assertion message. |
| Correct sum | 2 | Exit 0. No findings. |

Run `cargo test --locked --offline --lib panic_path_` in `runner/` for the five parser cases.
The location is a diagnostic hint. The reader does not verify the file or combine separate XML text segments.

## Can one unit hide a missing test list?

Yes. Compare `95d4750` and R-230 on Linux and macOS ARM64.
Use a disposable feature branch with two `[[test_list]]` commands, each running `cat cases`.
Give `api` two names and `web` one. Run `harness verify full --ci --step test-lists`.
Read the header in `gate.json` and the count and findings in `quality/test-lists.json`.

| Web condition | Before, no removal | R-230, no removal |
| --- | --- | --- |
| Both lists work | PASS | PASS |
| No base file or missing head tool | SKIP | SKIP with unit |
| Tool disappears after head or no base folder | PASS | SKIP with unit |
| Head command exits 1 | Exit 1, zero names | Exit 1, two API names |
| Missing head tool and both API files empty | SKIP, exit 0 | UNKNOWN, exit 1 |

For the first four rows, repeat with one API name removed.
Use a tool that renames itself after startup to simulate disappearance.
Remove only the web head file to make its command fail.
Run all 13 cases with QM-40 at report and gate. Each host gave the same 26 outcomes per version.
The control lost both API removals when the web head command failed.
R-230 kept all 12 removals per host. Each partial comparison kept a reason in the header.
The count measures listed names at the head. It cannot prove complete coverage.

In `runner/`, run `cargo test --locked --offline --lib test_lists::` and
`cargo test --locked --offline --test ci_base inventory`.
For the reader, run `python3 -B -m unittest tools.test_report_gate` at the root.
On macOS, four full runs with a removal and a failed web command gave reader exit 1 for inspection.
The reader withheld the private detail. The project fixture lacked a generated policy, so drift checks skipped.

**64-unit check.** Add 62 more units like web, each with a missing base file and one head test.
Remove the API test. Both hosts retained the removal, showed ten gaps and counted 53 more.
The report and gate runs took 0.31 and 0.28 seconds on Linux, 3.81 and 5.55 seconds on macOS.
These are single observations with small files and local commands.

## How often do test lists need the Git directory?

Once per `test-lists` check for the pinned path. Other parts of the runner also request it.
Repeat the [partial list trial](#can-one-unit-hide-a-missing-test-list) with plain `cat cases` commands.
Keep the API removal. Omit the base file in every other unit. Run the gate on Linux and macOS ARM64.

For process counts, set `GIT_TRACE2_EVENT` to a new absolute file only for the synthetic command.
Count top-level Git starts and the subset ending in `--git-common-dir`. Discard the trace.

| Units | All Git calls at `c8128d1` | R-231 | Directory requests before | R-231 |
| ---: | ---: | ---: | ---: | ---: |
| 2 | 45 | 42 | 7 | 4 |
| 8 | 57 | 42 | 19 | 4 |
| 32 | 105 | 42 | 67 | 4 |
| 64 | 169 | 42 | 131 | 4 |

For time, turn off tracing. Alternate the old and new debug builds over four pairs at 64 units.
Measure the command from start to exit. All 16 runs kept one removal, 63 gaps and exit 1.

| Host | Old median | New median |
| --- | ---: | ---: |
| Linux, four CPUs | 139 ms | 107 ms |
| macOS | 2,754 ms | 972 ms |

Each host also passed with all 65 names intact. Removing one gave exit 1.
For the tool check, give two units separate untracked `node_modules/.bin/vitest` scripts.
Make each log its unit outside the project and run `cat cases`. Add a pinned fallback.
Both units used their own script twice. Tracking the second script selected the fallback twice.
Moving it aside during the head call selected the fallback only at the base.

These are short local trials. Project tools can require fresh Git checks for tracked files.
Run `cargo test --locked --offline --lib language_inventory_keeps` in `runner/` for the plain case.

## How many index entries does a project tool need?

Run these checks in `runner/` with `cargo test --locked --offline`.

| Arguments | Before | R-232 |
| --- | --- | --- |
| `--lib project_bins_read_only` | 68 entries | Two. After an index edit, one. The full query still returns 67. |
| `--test ci_base literal_pathspecs` | A trial filter with inherited literal mode missed the removal. | The pinned tool found it. Exit 1. |

Use [Git pathspecs](https://git-scm.com/docs/gitglossary#Documentation/gitglossary.txt-pathspec).
Check both the environment entry and its descendants. Use only the fixed names in `PROJECT_BINS`.
Keep the final path comparison in Rust. Recheck the index for each command.

**Local timing.** Repeat the [path trial](#how-often-do-test-lists-need-the-git-directory) with 16 units.
Use an ignored `node_modules/.bin/vitest` script in each unit. Have it run `cat cases`.
Keep the API removal and 15 missing base files. Repeat with 8,192 tracked TypeScript files on both sides.
Use 128 files per folder. Alternate the order over four pairs per cell on ARM64.

| Median ms | No extra files, old → new | 8,192 extra files, old → new | Faster pairs at 8,192 |
| --- | ---: | ---: | ---: |
| Linux debug | 58 → 62 | 436 → 391 | 3/4 |
| Linux `harness-ci` | 133 → 118 | 509 → 393 | 4/4 |
| macOS debug | 1,279 → 1,262 | 2,994 → 2,801 | 4/4 |

All 48 runs kept the removal, 15 gaps and exit 1. Each small case won two pairs.
Git still reads the index. This trial measures the list command with local scripts, including checkout time.
It cannot predict total CI time or the cost of running Vitest.

## Can a slow index query outlast a test list?

At `98e5c02`, the timeout report waited for Git. Run this regression in `runner/`.

```sh
cargo test --locked --offline --test ci_base inventory_timeout_interrupts
```

The test blocks the Git query on a lock. Require proof that the worker started and released the build lock.
A watchdog releases a stranded worker. The old runner needed the watchdog.

Also run `--test ci_base inventory_rejects_a_failed_index`.
With a merge base, a failed index query must stop a timed list. Git can also report a missing repository.
In that case the old runner passed. Both failures now give exit 4. Neither prints the diagnostic marker.

For separate timing trials, set `timeout_s=1` for `test-lists`. Put a Git wrapper first on PATH.
For the project index query, write a marker, wait three seconds and write another.
The old runner left both markers. The new runner left only the first on macOS and Linux ARM64.
Both reported timeout and exit 1.

For the base trial, use two untracked Vitest scripts from the [path trial](#how-often-do-test-lists-need-the-git-directory).
Have both run `cat cases`. Remove one API test. Delay the first or third index query.
Time the whole command, including setup and cleanup.

| Linux, four CPUs | Before | R-233 |
| --- | ---: | ---: |
| No delay | 0.08 s | 0.09 s |
| First head query | 3.09 s | 1.20 s |
| First base query | 3.11 s | 1.21 s |

Both hosts caught the removal without delay. Each timed case stopped the new query before the second marker.
Only the original worktree remained. The step deadline excludes setup for the whole command.
This change covers the index query. Other Git operations can still wait.

## Can verification reuse the main checkout?

Run `cargo test --locked --offline --test ci_base linked_inventory` in `runner/`.
Run both removal cases in a linked worktree. Put the pinned tool in the main checkout only.
Count Git starts with `--git-common-dir` from the start of verification through the ledger write.

| CI push, one step | At `d55ac55` | R-234 |
| --- | ---: | ---: |
| Language lists | 4 | 1 |
| Rust nextest lists | 5 | 1 |

Both hosts found the removed test and recorded the run under the main checkout name there.
The language gate failed. The Rust report showed the finding and returned success.
The tests passed five more times on Linux ARM64.

Repeat the [index delay trial](#can-a-slow-index-query-outlast-a-test-list) with the same two units.
Delay the second `git rev-parse --path-format=absolute --git-common-dir` by two seconds.
Leave the one-second step limit in place.

| Whole command, one run | Earlier timeout | R-234 found the removal |
| --- | ---: | ---: |
| Linux ARM64 | 2.07 s | 0.06 s |
| macOS ARM64 | 2.96 s | 1.38 s |

The second call never started. Both runners returned 1 and removed the temporary checkout.
Delaying the first call still added time before the step. The new totals were 2.11 s and 3.54 s.
These trials measure a planted delay. They do not predict typical job times.

**Error records.** The first change still repeated the lookup after a failed index query.
In a linked worktree, fail the index query and reject any second directory request.
At `2d09af7`, the error record went to the linked checkout on both hosts.
The revised command returns 4, reports the index error and writes only to the main ledger.
An error before checkout resolution still uses the ordinary ledger lookup.

**Nested member.** Run `cargo test --locked --offline --test ci_base nested_member`.
Put a workspace below a Git root. Give its member a name and set `vcs = "git"`.
Run the probe with `--all-repos`. Repeat with a missing tool pin.
At `083e74c`, both records went to the outer checkout. Both belong in the workspace under the member name.

## Which steps take the most time in CI?

Take the latest 12 successful first attempts of the pull request workflow through
[run 49290739232](https://github.com/malivix/agent-harness-template/actions/runs/49290739232).
Count each run, including revisions. Compare job and step timestamps. Read the base build line in each fast log.
The fast job finished after the full job in all 12 runs. Each fast branch reported seven passes.

| Sample | Median seconds |
| --- | ---: |
| Workflow creation through required | 112 |
| Fast job | 104.5 |
| Runner install in fast | 13.5 |
| Verification in fast | 74.5 |
| Base build within fast verification | 15.8 |

A local fast run at `5ec5b54` spent 119 of 138 seconds on the runner test step, including compilation.
The hosted logs could not confirm the same split. This sample excludes failed runs.

Run these tests in `runner/`.

- `cargo test --locked --offline --lib slowest_steps`
- `cargo test --locked --offline --test ci_base -- inventory_times_both base_gate_fails_what`

On Linux and macOS ARM64, run `harness verify full --ci` with a synthetic push and a merge base.
Include the core checks. Add 1, 8 and 64 program steps that run `sh -c 'exit 0'`.
Sort the started entries in `timing.json` by descending `wall_ms`. Keep file order for ties.
The three displayed times matched the first three entries for all six runs.
Repeat the eight-step case with the second program returning 7. Both hosts kept the failure and log path.
Neither printed the extra line. The timing line supplies no evidence of a passing check.

The [hosted run](https://github.com/malivix/agent-harness-template/actions/runs/49293916874) printed 56.6 s for runner tests and 15.0 s for Clippy.
The checkout reader rejected the new line. Repeat `python3 -B -m unittest tools.test_ci_checkouts -k step_times`.
The reader must accept the line only before the branch totals. Compare output and saved bytes with the original report.

## Can a failed Git query start an unlocked build?

Yes at `6e25463`. Delete a committed `Cargo.lock` in a temporary Rust package.
Use `cargo check --offline --locked` as a full CI step. Run with a push event and a merge base.
Make Git return 7 only for the lockfile lookup. Repeat with ordinary Git and with a new library.

| Linux and macOS ARM64 | Earlier runner | R-236 |
| --- | --- | --- |
| Git error | Exit 0, lockfile recreated | Exit 4, no lockfile |
| Deleted lockfile | Cargo rejected the build | Same |
| Existing lockfile | Passed without a tree query | Same |
| No lockfile on either side | Created the lockfile | Same |

In `runner/`, run `cargo test --locked --offline --test ci_base cargo_lock_` and `cargo test --locked --offline --lib cargo_lock`.
The one-second case holds a simulated build lock until a watchdog intervenes. Require release before the watchdog.
Both hosts previously reported two passes. Both now report timeout and neither starts the program.

**Scale.** Expand one step to 128 units. Remove the committed lockfile.
Use a shell program named `cargo-probe` that records its arguments. Count Git calls for that path.
Both hosts went from 128 queries to one. All 128 commands kept `--locked`.
With eight units, let the first invocation create a missing lockfile. All seven later calls kept the flag.
These trials measure setup. Cargo compilation and shared target waits remain separate costs.

**Shared time.** Use a two-second step. Delay a successful lookup by 1.2 s, then let the program sleep for 1.3 s.
Write markers at program start and end. At `6e25463` both hosts passed. Now both started the program and stopped it before the end marker.
Repeat with one delay reduced to 0.1 s, then the other. Both controls passed on each host.
At `f7e8d09` an unreadable local path could still remove the flag. A timeout before launch could report that a tool ran.
Repeat the six lockfile tests above to cover both cases.

## Can Cargo workers share more builds?

Run the [three rotations](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#compare-cargo-workers) on ARM64.
Use four Linux CPUs with Cargo 1.100.1 and macOS with Cargo 1.100.0.
Run `python3 -B -m unittest tools.test_probe_cargo_workers` on each host.

Check each of 24 packages separately. A relay forwards four feature combinations to a shared library.
Use one target folder for serial checks. Give each of four parallel workers its own folder.
Assign six packages per worker in rotation or group them by feature set.
Change a build script input and add a local error. Require seven E0308 errors and one E0425 on the expected packages.
Undo both edits. All 24 must pass again.

| Host | Mode | Clean ms | Fault ms | Repair ms | Clean KiB |
| --- | --- | ---: | ---: | ---: | ---: |
| Linux | serial | 938 | 653 | 607 | 21116 |
| Linux | alternate | 591 | 239 | 212 | 60348 |
| Linux | grouped | 474 | 206 | 191 | 30936 |
| macOS | serial | 2555 | 1773 | 1763 | 5116 |
| macOS | alternate | 1520 | 794 | 714 | 12348 |
| macOS | grouped | 1205 | 623 | 634 | 6936 |

These are medians of three runs. Time includes Cargo and result checks. Disk use comes from `du -sk` after the phase.
Across both hosts, all 144 planted failures matched. All 432 repair checks passed.
Grouping used less space than round-robin and more than serial.
Measure uneven package costs and total CI time on a real project before changing scheduling.

**Recovery.** In separate Linux containers, limit the temporary filesystem to 42 MiB.
Then repeat with 384 MiB. Start with serial checks. When the build script reads `12`, write a marker and pause for 850 ms.
On the marker, send TERM to the Cargo process for that check. Verify the executable and process ID first.
Confirm a full disk in the first case and termination in the second.
Both returned 2 without a table. A fresh container passed all three modes.

## Can a fresh worker write less test data?

Yes. Use Linux ARM64, four CPUs, Rust 1.100.1 with Clippy and an offline registry.
Start from the same runner sources and use fresh target folders. Keep debug and lint settings.
Run `harness verify fast --ci --step runner-test` at a simulated default branch push.
Compare the original step and the [CI setting](../../packs.md#set-a-program-value-for-ci).
Measure elapsed seconds and `du -sk` under each target. Compare sorted passed and ignored test names.

| Test build | Seconds | Debug folder, KiB | Incremental data, KiB | Passed | Ignored |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default | 33.92 | 1,252,992 | 522,268 | 1,328 | 41 |
| CI setting | 30.54 | 732,136 | 0 | 1,328 | 41 |

The two lists matched. The ignored tests need separate checkouts or tool installations.
In an earlier trial at `0e83e5a`, alternate the order over two pairs.
Run `cargo test --locked --offline --no-run --message-format=json` with and without `CARGO_INCREMENTAL=0`.
All four builds produced the same 28 test target names. Output fell from 1,252,404 to 731,892 KiB.
Build times were 17.65 and 20.68 s by default, 17.22 and 17.96 s with the setting.
These trials establish a disk saving. Hosted times can vary.

**Fault and repair.** On macOS and Linux ARM64, give a temporary Cargo library one test.
Use the same CI setting. Check `2 + 2 == 4`, change the expected value to 5 and restore it.
With and without `--ci`, exits were 0, 1 and 0. Only local runs wrote incremental files.
In `runner/`, run `cargo test --locked --offline --lib --test ci_base ci_env`.

**Fixture failure.** Linux returned “Text file busy” when the deadline test launched a new copy of the helper.
Five repeats passed even before the change. To check for copies, limit a Linux test process to 1 MiB per file.
Start the built `verify_runner` test executable with `--exact tests::fast_tier_deadline_fails_remaining_steps`.
The copy exceeded the limit. The Unix link passed with the same deadline and log checks.

**Upgrade.** On macOS ARM64, install a core folder without Git using the runner and template at `0e83e5a`.
Add a local program that records `MODE`. Set `env = { MODE = "local" }`.
With the new runner, preview the upgrade and apply it. Both kept the local gates file.
Add `ci_env = { MODE = "worker" }`. The old runner rejected the key with exit 3 before launch.
The new runner wrote `local` without `--ci` and `worker` with it. Another upgrade kept the file and the CI result.

## Can tests reuse the branch build?

Use Linux ARM64, four CPUs, Cargo 1.100.1, Clippy and an offline registry.
Start each run with the runner at `e5d96e2` and fresh install, target and intermediate folders.
Use a default branch push in a disposable repository. Copy [the installer](../../../runner/ci-branch.py) into both cases.

1. For the control, install with `cargo install --locked --profile harness-ci --path runner --root "$root"`.
   Give verification a separate empty target. Clear the checkout's Cargo output before each run.
2. For reuse, run `python3 -I -B runner/ci-branch.py 480` with `GITHUB_JOB=fast` and a private `RUNNER_TEMP`.
   Give `GITHUB_PATH` and `GITHUB_ENV` empty files. Apply their contents before verification.
3. Run the installed `harness verify fast --ci --step runner-clippy --step runner-test`.
   Count Cargo's compile lines in test stderr. Compare sorted passed and ignored test names with the control.

The initial comparison used a shell script with the same Cargo settings and a five-second cleanup grace.
No timeout fired. These times exclude setup, base checks, formatting and runner queues.

| Order | Mode | Install (s) | Install and checks (s) | Compile lines in test step |
| --- | --- | ---: | ---: | ---: |
| 1 | Reuse | 9.70 | 40.94 | 1 |
| 2 | Control | 8.13 | 46.17 | 28 |
| 3 | Control | 8.25 | 45.91 | 28 |
| 4 | Reuse | 9.36 | 40.74 | 1 |

All four lists matched with 1,328 passes and 41 ignored tests. The dev build enables debug assertions.
Full, scheduled and merge-base builds keep their previous profiles. No job imports another job's output.
An earlier control reused the checkout's target. Exclude its 0.038 s install.

A separate fault trial shortened the setup limit to 0.3 s. A worker ignored TERM.
With a one-second grace, the shell exited first. The worker wrote `late` after two seconds.
The shell command with `timeout -s KILL` passed on Debian 12. On [hosted Ubuntu 26.04](https://github.com/malivix/agent-harness-template/actions/runs/49309903511)
the worker still printed `late`. Start Cargo in its own session. Signal its group on timeout, TERM or interrupt.
The test failed when the installer stopped only Cargo. With group cleanup all four cases passed ten times on Debian.
On macOS and Linux, send TERM or INT to the installer after a test worker prints `ready`.
Repeat with a wrapper that sends the signal before `Popen` returns the handle.
The first wrapper trial left a late write. Record cancellation until the installer owns the group.
Both signals then stopped the worker in both trials without exporting paths.
Discard interrupted workers. The check covers only that process group.

On Linux, run `cargo test --locked --offline --test dogfood branch_install` in `runner/`.
The previous command wrote to a shared path. The trial checks fast and full in the same parent folder.
It plants a compiler error and requires a failed install with no path or environment output.
After the setting merges, run `harness sync`. Only the four install lines in the two workflows should change.
The regression uses a FIFO with a bounded reader. Restore the earlier command and its timestamp after compiling the test.
A compiled copy of the setting kept the earlier result. Read the current command and script at test time.
The same executable caught the old command and passed after the repair.

## Can a project plan Linux release setup offline?

Run `python3 -B -m unittest tools.test_plan_ci_releases`. Apply each valid patch to a fresh fixture.
The first planner accepted a second restore, an oversized result and the revision of an enclosing repository.
The revised planner stopped before writing a patch. Both CPU choices passed.
Repeat the [Linux trial](../../guide/ci-tools.md#test-a-fresh-linux-worker) to check real releases.

On a disposable copy of an existing project, the old runner pin stopped the plan.
Set the candidate revision in the copy. Apply the patch and repeat the plan.
Four binary hashes matched. Existing setup kept its order. The second run wrote no patch.
Simulate the settings merge. Upgrade and sync. Check both workflows and repeat the upgrade.
The local gates, policy and quality settings stayed byte-identical. No further update was due.
This trial did not run the project's CI or measure its speed.

**Worker setup (R-248).** On a minimal emulated Linux x64 worker without curl,
the download helper staged zero of three tools. After the download moved behind worker setup,
the old planner reported a second restore. The project had only one.
In the [planner tests](../../../tools/test_plan_ci_releases.py), the first patch added hashes only.
The next run wrote no patch. A separate test caught a modified planner that accepted two downloads.

The [setup procedure](../../guide/ci-tools.md#prepare-a-patch-offline) kept the order in both workflows after sync.
The installer trial used a local stand-in for curl with four pinned x64 archives and the real installer.
With downloads blocked, a warm cache supplied all three PR tools and all four scheduled tools.
After one archive changed, the installer reported the missing tool.
When downloads resumed, only that archive needed a request. The trial excluded worker provisioning and network time.

## Can Cargo reuse C++ objects after a server restart?

Run `python3 -B -m unittest tools.test_probe_native_cache` and the [native probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#check-a-native-compiler-cache).
Use canonical paths. Run five pairs per host from the R-206 trial. Use `clang++` on macOS and `g++` on Linux.
With direct mode off, all ten repairs hit. Each run matched all nine controls.
Direct mode on gave five mismatches in eight comparisons per run. Reject it before testing recovery.
The first revision hid those mismatches behind a later cache miss. The revised probe keeps the original finding.
A hit from a wrapped control hid a miss from the repair. Require zero hits after the fresh control and one after the repair.

**Cargo sample.** Use runner `1ddf221`, Debian 12 ARM64, four CPUs, Rust 1.100.1, GCC 12 and sccache 0.21.0.
Build a disposable library with `cc` 1.11.3 in parallel mode. Disable debug symbols for that package.
Use six files under `duckdb/` from the bundled archive of `libduckdb-sys` 1.20001.0.
Check the crate SHA-256 `d1c27e11ec482b43f1e55c782835ec441b3f188a065bfa0d8962b1ba678711ed` before extraction.
Use the base, core functions and Parquet include paths and definitions. Set `NDEBUG` and C++17.

| Folder | Files |
| --- | --- |
| Root | `ub_src_transaction.cpp`, `ub_src_common_adbc_nanoarrow.cpp`, `ub_extension_core_functions_scalar_union.cpp` |
| `extension/parquet` | `column_reader.cpp` |
| `third_party/zstd/compress` | `zstd_compress_sequences.cpp` |
| `third_party/brotli/dec` | `state.cpp` |

Run the [Clippy trial](../../guide/ci-tools.md#try-c-caching-in-one-cargo-step) with `--offline --locked --all-targets --message-format=json`.
Remove the sample target between checks. Compare each object by name and SHA-256 with the uncached build.
Keep the cache outside the target. Restart the server for each cached run. Time verification only.

| Cache | Control (s) | Fill (s) | Warm checks (s) |
| --- | ---: | ---: | --- |
| Local disk | 6.254 | 6.446 | 1.374, 1.528, 1.410 |
| Loopback S3 | 5.953 | 5.972 | 1.461, 1.469, 1.506 |
| Same store, 80 ms added per response | Same | Same | 1.689, 1.870, 1.706 |

For S3, serve objects in memory on loopback. Disable network access outside the worker.
After fill, use [read-only mode](https://github.com/mozilla/sccache/blob/main/docs/S3.md).
Delay responses by 80, 0, 0, 80, 80 and 0 ms in that order.
Each warm run had six hits. The server also read its check object. Seven reads transferred 696,705 body bytes. No writes occurred.
In each store, prepend `#error native_trial_fault` to the zstd file. Clippy failed with the marker.
The other five objects hit. After repair all six matched. A second uncached local control took 5.688 s.
Stop the S3 store. Server startup failed.
A separate uncached run matched all six in 7.270 s. The first experiment also tried to start the server for that control and failed.

This sample covers six of 370 manifest files. It excludes server startup, TLS, R2, full linking and project tests.

## Can the first change remove a check input?

In `runner/`, run `cargo test --locked --offline --lib tip_input_removal`.
For a CLI trial, use a Git project with a single fast gate named `quick`.
Set `uses = ["active.cfg"]`. Commit that file. Point `origin/HEAD` at `origin/main` and start a branch there.
Run `git rm active.cfg`, then `harness verify fast --staged --step quick`.
Repeat with one and two commits on main. Restore the file and check again.

| Local result on macOS ARM64 | At `6eb6ab3` | With R-242 |
| --- | --- | --- |
| First change removes the file | SKIP, exit 0 | UNKNOWN, exit 1 |
| Removal after a documentation commit | UNKNOWN, exit 1 | UNKNOWN, exit 1 |
| Restore the file | Run | Run |

The same tip still selects all packages. Checks that need a merge base retain their skip rules.
An untrusted first run still lacks a comparison. The CI path is unchanged.
The [staged trial](#can-a-second-checkout-confirm-a-squash-without-the-original-file) still applies.
At this revision a program could read a working copy that hid a staged failure. See the [repeat](#can-an-unstaged-edit-hide-a-staged-failure).

## Can an unstaged edit hide a staged failure?

At `a127944`, yes. Stage a file that fails a shell check. Delete only the working file.
The same staged run then passed. With R-243 both attempts fail. The deletion stays in place.
Run the [CLI test](../../../runner/tests/first_run.rs) with `cargo test --locked --offline --test first_run staged_fault` in `runner/`.
Then run `python3 -B -m unittest tools.probe_gate_reports.IsolatedRepeat` at the root.

| Trial | First result | After repair |
| --- | --- | --- |
| Relative hook index and path filter | Skip | Selected and failed |
| Valid `git commit -a` with pre-commit active | Index lock error | Committed |
| Matching checkout with ignored dependency | Missing in private copy | Used installed copy |
| Program stages another file | Passed | UNKNOWN in gate and CLI |
| Staged deletion with ignored copy | Passed | Failed |
| First SHA-256 index on Git 2.39.5 | Wrong object format | Failed at the intended check |
| Report in a private copy | Lost on cleanup | Saved in project scratch |
| Program restores a deleted input in a private copy | Passed | UNKNOWN after both steps |
| Local executable with staged mode 0644 and `core.filemode=false` | Passed | Failed |

Test both object formats on macOS and Linux ARM64. Include a real pre-commit hook in a disposable repository.
Stage a fault, remove the working file and attempt a commit. Require the failed check and the original index tree.
Repeat with a relative link. In a separate trial, stage another file while a check waits. Require exit 1.

**Local cost.** Use `prepare` from the report probe. Commit 50 folders with 100 identical text files each.
Stage a change to `note`. Run `verify fast --staged --step unit` with the old and new debug builds.
For the third case edit one tracked text file after staging. Rotate the first case over three rounds.
On macOS ARM64 with 5,007 paths the medians were 0.530 s before, 0.577 s for matching files and 1.628 s for a private copy.
These timings cover a shell check and cleanup. A cold package build can cost more.

Keep the [limits](../../../THREATS.md#t-07) in mind. Repeat on the committed tree before delivery.

## What remains after the integration tests?

1. Start in `runner/` in a disposable checkout. Install all pinned Rust components before disconnecting the worker.
   Use an ignored path. Otherwise, R-32 can reject a test project that has Git disabled.
2. Run the tests twice. Expect `test result: ok.` for each suite and `Empty test folder` after each run.

   ```sh
   mkdir -p target || exit 1
   CARGO_TARGET_DIR=$(mktemp -d "$PWD/target/trial.XXXXXXXX") || exit 1
   export CARGO_TARGET_DIR
   for run in 1 2; do
     cargo test --locked --offline --test first_run --test monorepo --test no_vcs \
       --test install_tier --test improve_evidence --test stats --test multi_repo --test ci_base || exit 1
     files=$(ls -A "$CARGO_TARGET_DIR/tmp") || exit 1
     test -z "$files" || exit 1
     echo 'Empty test folder'
   done
   ```

| macOS ARM64, first run | Entries at `423a553` | With R-244 |
| --- | ---: | ---: |
| Seven suites with process IDs in paths | 4,239 | 0 |
| Reusable `ci-base` folder | 7,787 | 0 |

All 145 earlier tests passed. Three new cases cover a live peer, a linked worktree and 100 occupied names.
On macOS, a missing Git command caused a panic. The test removed its own folder and kept an older marker.
Without the pinned components, the offline Linux worker failed 13 base builds.

An abrupt stop can leave a folder. The next test skips it.
After 100 collisions the helper returns `AlreadyExists`.
Keep [separate checkouts](#can-two-runner-test-processes-share-a-checkout) for the full suite.
This trial excludes the shared unit-test fixtures and optional external tests.

## Can an incomplete list hide a test?

At `c49e7fe`, a repeated case name could hide a removed test.
A conflicting total or a missing filter status could also pass.
With R-245, each invalid list stops the check with exit 4. No gate record remains.

1. In `runner/`, run `cargo test --locked --offline --lib checks::test_integrity::`.
   Expect all tests to pass. Check the [total](https://docs.rs/nextest-metadata/latest/nextest_metadata/struct.TestListSummary.html)
   before applying the [filter](https://docs.rs/nextest-metadata/latest/nextest_metadata/enum.FilterMatch.html).
2. Run `cargo test --locked --offline --test ci_base inventory_`. Expect all tests to pass.
   A bad head stops before checkout. A bad base still runs cleanup.
3. Run `cargo nextest list --locked --workspace --message-format json`.
   Compare the distinct names with status `matches` against `running_names`.
   With nextest 0.9.152 both counts were 1,339 of 1,380 cases. The sorted names matched.

For the scale trial, give 100 suites 500 cases each. Use a distinct package per suite.
Mark every twentieth case as a mismatch. Add one selected case only to the base.
Load both strings. Time `no_longer_listed` with no moves or manifests. Require that one finding.
Measure peak process memory with `/usr/bin/time -l`. Rotate the order over six runs per build.

| Median on macOS ARM64, Rust 1.100.0 debug | Comparison | Peak memory |
| --- | ---: | ---: |
| `c49e7fe` | 511.5 ms | 111.2 MB |
| R-245 | 305 ms | 29.6 MB |

The time excludes compilation, Git and source analysis. It cannot predict the cost of a cold build.

## Can a worker reuse Linux tool archives?

The [Linux trial](../../guide/ci-tools.md#test-a-fresh-linux-worker) ran on ARM64 with Rust 1.100.0.
Local copies supplied the catalog archives. The outage blocked the download and the registry request.

| Case | Result |
| --- | --- |
| First install | Three matching binaries and records. Lychee stayed out. |
| Outage | Three hits. Only Lychee needed a download. The normal installer reported the registry failure. |
| Recovery | Four matching binaries and records. All five planted faults were detected. Each repair passed. |

On macOS ARM64, four concurrent checkouts staged four Linux x64 archives each from one empty cache.
All executable hashes matched. The trial did not run the binaries.
The first group made 14 local requests. Four fresh checkouts made none.
With one damaged archive and the publisher offline, three tools remained.
Recovery fetched only the damaged archive. The next run made no requests.
The target project's job time remains unmeasured.

## Can a clean case hide a suite error?

[V: macOS ARM64, synthetic] Use a shell exporter that exits zero and writes one passing case.
Set one of five conditions per run. Report a root failure, a nested error, a repeated
counter, a nonnumeric counter or an error on an empty sibling suite.
For nextest include the root total, timestamp and case identity.
Run `harness verify fast --step quick` and compare the exit, gate and quality records.

| Reader and output | False passes at `b1220d6` | False passes with R-303 |
| --- | ---: | ---: |
| Generic, fixed path | 5/5 | 0/5 |
| Generic, `{junit}` | 5/5 | 0/5 |
| Nextest, fixed path | 4/5 | 0/5 |

All 15 results became or stayed `UNKNOWN` with exit 1. In each group five controls
passed, including a skipped case beside a pass and a repair. An explicit failure,
a retry error and exit 7 each failed. With pytest 9.2.0, gotestsum and nextest 0.9.152,
one real test per tool passed, failed on a planted fault and passed after repair.

Across the three outputs, all nine literal and encoded zero controls passed.
All 18 encoded failures, double escapes, invalid references and duplicate zeros gave `UNKNOWN`.

For 50,000 passing cases, alternate order across six pairs of debug commands per layout.
Median elapsed time with one suite went from 153.8 to 156.1 ms.
With 1,000 suites it went from 156.1 to 160.3 ms. This includes copying the XML and
excludes test execution. Results varied across runs.

A separate immediate retry wrote no XML after a pass. Both fixed paths still passed
on the previous file. The per-run path gave `UNKNOWN`. See [OQ-010](../../owner-queue.md#open).
The summary check cannot detect a consistent omission or prove who wrote a report.

## Can a summary hide a missing test result?

On macOS ARM64, the command trial used a successful exporter and a fresh nextest report.
The control at `d232ab9` reported two examined tests for a single passing case.
The new runner returned `UNKNOWN` and exited 1. The matching report passed.

| Input to the full test step | Control | Candidate |
| --- | --- | --- |
| Missing, extra, repeated or absent case | PASS | UNKNOWN |
| Only a skipped case or a case without an identity | PASS | UNKNOWN |
| Root reports failures or errors without a failing case | PASS | UNKNOWN |
| Same test name in two binaries | PASS | PASS |
| Failed attempt with a conflicting root count | FAIL | FAIL |

The public command also accepted a report from 1,128 library tests with nextest 0.9.152.
Two Linux ARM64 integration tests passed together. A missing service setting produced two findings.
The local full step replayed both reports with a fresh timestamp. The original test runs used the fast step.
Five alternating pairs timed the full command with debug builds and synthetic reports before the control character check.
At 1,000 cases the median rose from 116 to 128 ms. At 25,000 it rose from 283 to 356 ms.
One candidate run took 1,246 ms. Other checks ran on the same host.
These totals include the exporter and file operations. They exclude test execution.

The check cannot detect a missing result if the exporter also lowers the total.
Fixed paths still need exclusive access. See [OQ-010](../../owner-queue.md#open).

Run these commands in `runner/` on Unix.

1. Run `cargo test --locked --offline --test no_vcs nextest_`.
   Expect `5 passed; 0 failed`. The cases cover missing results, XML spacing, equivalent names, retries and control characters.
2. Run `cargo test --locked --offline --lib parsers::test::`.
   Expect `18 passed; 0 failed`.

## Can four jobs share one download?

Run `python3 -B -m unittest tools.test_ci_releases.Releases.test_one_publisher_response_serves_four_cold_checkouts`.
The publisher serves one copy. At `bb0429e` four requests left three checkouts without the tool.
With R-249, one request supplied all four. Each checkout recorded the expected hash.
Run `python3 -B -m unittest tools.test_ci_releases.Releases.test_waiters_share_the_retry_after_a_failed_download`.
All four jobs report an empty cache before the publisher can respond.
If the first download fails, that job leaves the tool for the normal installer. One retry supplies the other three jobs.
Both cases passed 15 consecutive runs.

The Linux ARM64 trial used four CPUs, four fresh checkouts and four scheduled release archives.
Each group shared a new cache. Alternate the old and new helpers for three pairs.
Measure the slowest checkout in each group. Check each executable and its installer record.

| Simulated publisher | Cold requests | Median before | Median after |
| --- | ---: | ---: | ---: |
| Local files with 200 ms delay per request | 16 → 4 | 1.18 s | 1.06 s |
| Shared link at 32 MiB/s | 16 → 4 | 3.06 s | 1.30 s |

The link model serialized delays proportional to archive size. It excluded network setup and the normal installer.
An earlier version increased local time from 1.19 s to 1.31 s. The local samples overlap.
Use request counts to assess reuse. Measure actual job time on the target workers.
Warm runs made no requests. Repairing one damaged archive took one request instead of four.
Killing the publisher job released its lock. With a held lock, a second job fetched its own copy after five seconds.
A stalled download after that wait ended about 15 seconds from the start. No worker setting changed.

## Can a queued job lose the PR commits?

Create a preview and a later merge with the same tree and parents but different commit IDs.
Fetch the later merge as the target tip. Git now selects the PR head as the common ancestor.
The range from that commit to the PR head is empty.

| Case | At `95d3312` | With R-250 |
| --- | --- | --- |
| Valid commit | UNKNOWN, examined nothing | PASS |
| PR changes the local runner and includes a planted fault | PASS | FAIL from the original runner |
| PR removes an incompatible version pin | UNKNOWN in the commit check | Exit 4 at the version check |
| Wrong first parent or unrelated target | No preview check | Exit 4 before the build |
| Target adds a commit check after merge | UNKNOWN | PASS from the new check |
| Event file exceeds 25 MiB | No size check | Exit 4 before parsing |

Run `cargo test --locked --offline --test ci_base queued_preview` in `runner/`.
The six tests cover PR and review events. Direct branch comparisons keep the usual merge base.
Each process reads the preview event once. The input bound allows room for a
[25 MB webhook payload](https://docs.github.com/en/webhooks/webhook-events-and-payloads).
An older runner built from the base still uses its own comparison logic until that base contains the fix.

### What if the CI caller stops the CLI?

At `be99c3c`, stopping the CLI left the active CI step running.
The next job could not take the build lock. The step had time left on its own clock.

| Kill the CLI while this process holds the lock | Before | With R-251 |
| --- | --- | --- |
| Worker under a program step | Held | Released |
| Worker with the output pipe of an exited test lister | Held | Released |
| Verifier built from the merge base | Held | Released |

In `runner/`, run `cargo test --locked --offline --test ci_base cancelled_ci_` on Linux or macOS.
The worker sends a loopback message once it owns the lock. Stop the CLI and wait for cleanup.
A fourth case stops the CLI during the final Git query. Let the query finish.
An intermediate build published a completed gate in this case.
The verifier now checks for cancellation before publishing the gate, including after staging a snapshot.
On Linux ARM64 the three lock controls failed against the original binary.
The fourth failed against the intermediate build. Four repeats passed on the candidate.

For a separate trial, use nextest 0.9.152 on a one-test Rust workspace.
Have the test lock a file, write its PID and wait on a second lock held by the fixture.
Run `harness verify full --ci --step test-all` in a fresh process group. Confirm the test has its own group.
Send TERM, KILL or INT to the CLI, or TERM to the CLI group. Use a fresh run for each signal.
Check the first lock before releasing the second. On Linux ARM64 the original held it after one second in all four cases.
The candidate released it in all 12 trials. All 12 immediate reruns passed.

The trial stopped the caller. It did not kill every process at once.
A worker crash, an older nested verifier or a detached process can still require isolation.
Check cancellation on the target worker and verify service cleanup before rollout.

### How long can the required job wait?

In one project, 11 completed runs ended in failure. Four required jobs waited over ten minutes.
Subtract the later of the fast and full finish times from the required job's start time.
Measure execution separately. These times include dispatch delays.

| Interval | Median | Longest |
| --- | ---: | ---: |
| Wait for start | 21 s | 27 min 44 s |
| Execution | 5 s | 8 s |

In `runner/`, run `cargo test --locked --offline --test first_run result_worker`.
Check that a branch edit stays held. After merge and sync, compare the workflow with the original.
Only the required job's `runs-on` line must change. Remove the key and repeat to restore the original.

In a disposable checkout, try a hosted label and a custom pool.
Check the workflow with actionlint. An unknown custom label failed the check.
For each version, pass all pairs of success, failure, skipped and cancelled to the result step.
Only the `success, success` pair passed in each set of 16. This tests the shell rule locally.
It does not measure worker availability or a live speed gain.

### Can a clean merge break a Rust lockfile?

Yes. One branch removed a package version. The other moved a dependency to that version.
Git merged the changes without a conflict. The resulting lockfile named a missing package version.
The [local merge](../../guide/ci-tools.md#check-a-rust-merge-before-a-long-build) reproduced the merged tree ID.

| Checkout | Locked metadata with `--no-deps` | Full locked metadata |
| --- | --- | --- |
| Target | Passed | Passed |
| Pull request | Passed | Passed |
| Merge | Passed | Failed |
| Merge with one dependency reference repaired | Passed | Passed |

On macOS ARM64 with Cargo 1.100.1, repeat each offline check five times in random order.
The full check caught the broken merge five times. Median time was 343 ms with cached packages.
The repaired merge took 458 ms. On Linux ARM64 the locked build also failed before repair.
The repaired checkout built the project helper and listed integration tests.

A different base, a dirty clone and a missing commit stopped the rehearsal.
A separate clean merge passed. An empty cache gave the same exit code as the bad lockfile.
Read the error before changing dependencies. This check covers dependency resolution only.

### Can Go CI require a binary and skip the runner build?

**Proposed (R-254), 2026-12-14.** Yes, in a local workflow trial.
For the initial trial, use [the binary settings](../../guide/ci-tools.md#require-a-verified-runner) in a new Go repository.
Check both generated files with actionlint. Check that all five jobs use the same command. Repeat it with fresh job folders.

| Worker input | Result |
| --- | --- |
| Native copy | Five restores, median 2.56 s |
| Single gzip member | Five restores, median 3.78 s |
| Missing or incorrect file, both modes | Four failures before PATH changed |

Times include a local clone, verification and byte comparison on macOS ARM64 under load.
The generator used the working build. The helper came from `3f35b57`.
The trial measures neither network time nor production job time.
Run `binary_only_jobs_never_build_the_runner` and `go_ci_installs_only_the_pack_tools_once` in the runner tests.
Keep the scheduled Cargo tool and the Rust pack components. Confirm the restore on each worker before rollout.

Repeat with an unavailable `template_repo` and set `HARNESS_TEMPLATE_MIRROR` to a local repository.
At `f39b8e0`, five installs per format took a median 1.62 s for native files and 1.56 s for gzip.
Both formats stopped before PATH changed for an absent mirror, a relative path or a missing commit.
The upgrade job used the same checkout. Check direct repository access before you disable binary mode.

### Can one worker serve two runner revisions?

**Proposed (R-255), 2026-12-14.** Yes, in an offline Linux x64 container on an ARM64 Mac.
With one file the second build missed. With a [worker directory](../../guide/ci-tools.md#run-two-runner-revisions-on-one-worker), both builds restored.

Use the helper at `765632d` with separate locked Rust 1.100.0 musl builds of `3f35b57` and `fde86b3`.
Copy each archive to a separate file outside the directory. Check both file hashes.
With the directory unset, confirm that only the first build restores from the first file.
Run as a non-root user. Repeat three times with a fresh directory.

| Trial per repeat | Result across three repeats |
| --- | --- |
| Four concurrent staging commands, two per build | 12 succeeded. Each directory held two complete archives. |
| Twelve alternating jobs, four at a time | All 36 matched the original executable bytes and ran `doctor`. Median restore times were 474, 484 and 468 ms. |
| Swap the two archive pins | Six refusals. No installed file. |
| Remove each archive. Restore from its separate copy with the directory unset. Retry with both paths set. | All six direct restores passed. All six directory misses stopped. The other build and each retry after repair passed. |

Time the helper only. Exclude checkout, byte comparison and `doctor`. These local times cannot predict hosted CI.
The old builds supply test inputs. Existing workflows use their own pinned helper.
Run `python3 -B -m unittest tools.test_ci_runner` for the regression cases. Repeat on a shared worker before adoption.

### How long does a pinned install take with the mirror?

**Local trial, 2026-12-14.** Use the [required binary](../../guide/ci-tools.md#require-a-verified-runner) at `2183859`.
Build once for Linux x64 musl with Rust 1.100.0 and the locked CI profile.
Stage the archive and three template revisions in a read-only worker image.
Run as a non-root user in an offline Linux x64 container on an ARM64 Mac.

1. Run the generated installer in five fresh job folders at once. Repeat three times.
2. Time the mirror clone, checkout, binary checks and PATH write together. Run `doctor` separately.
3. Repeat with an empty archive directory. Then put incorrect bytes under the expected archive name.

All 15 restores and doctor checks passed. Median install times were 2.21, 1.77 and 1.96 s.
Both bad inputs stopped before the PATH write. No job compiled the runner.
The trial excludes worker deployment, tool setup and live queue time.

### What if the PR merged before we saved the record?

**Proposed (R-256), 2026-12-14.** To inspect a direct squash, run this command in the repository.
Use the PR number and the run ID for its head. If you have the independent review IDs, add `--reviewed BASE HEAD`.

```sh
python3 -B tools/probe_merge.py PR RUN --audit-merged
```

The [probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/tools/probe_merge.py) reads both job logs, the preview parents, the squash and the run history.
It writes no record. Exit 0 requires matching checkouts, both live PR links and a successful `required` job before merge.
A tie to the second fails. A tree match alone cannot establish the PR link, review or rule enforcement.
Keep the [pre-merge record](#can-an-agent-compare-the-merged-files-with-the-preview) when available.

We selected the only PR run of `ci.yml` for each head in ten consecutive template squashes.

| Observation | PRs 156 to 164 | PR 165 |
| --- | --- | --- |
| Fast and full checkout trees matched the squash | 9 of 9 | Yes |
| Required job finished | 34 to 88 s before merge | 12 s after merge |
| Both live PR links present | 0 of 9 | No |
| Audit exit | 1 for all nine | 1 |

GitHub refused access to the rule suites. The times cannot explain why the merge went through.
For an offline repeat, run `python3 -B -m unittest tools.test_ci_checkouts -k test_audit`.
The cases include a late success, a tie, a changed tree, a different attempt and missing links.

### Can four jobs skip the template clone?

**Proposed (R-257), 2026-12-14.** Yes, when setup needs only the pinned tools.
A first trial used a Git archive. The archive omitted a helper file marked `export-ignore`.
The [worker option](../../guide/ci-tools.md#restore-only-the-template-tools) uses `git restore` with a private index.

Use a disposable copy of the Go adopter at `c8f27d0`. Enable the required binary in the trial base.
Generate both workflows with the candidate runner. Keep the helper and binary at `2183859`.
This trial measures installer time only. The older binary generates different workflows.
Use the same revision for the generator and installed runner before you check workflow drift.
Check both workflows with actionlint. Use a read-only bare mirror and the matching gzip archive.
Run the installers as a non-root user in an offline Linux x64 container on an ARM64 Mac. Omit Rust from PATH.

1. Run fast, full, scheduled and improve installers concurrently in fresh job folders.
2. Switch the worker variable between `0` and `1`. Reverse the order in the second pair.
3. Time the command through the PATH write. Compare the binary SHA-256 and run `doctor` separately.

| Median per four jobs | Pair 1 | Pair 2 | Pair 3 |
| --- | ---: | ---: | ---: |
| Full clone | 1031 ms | 987 ms | 1002 ms |
| Tools only | 548 ms | 533 ms | 525 ms |

All 24 binaries matched. Each passed `doctor`. Only full clones had Git history and runner source.
With the option on, the upgrade installer kept its full checkout at the pinned commit.
Missing and incorrect archives, absent and relative mirrors, a missing commit, an occupied directory and an invalid mode all failed before PATH changed.
A fresh retry passed. These times exclude queueing, deployment and project checks.
Repeat the local fixture with `cargo test --locked --offline --lib tools_only_restores` in `runner/`.

After adding the log message, repeat under load from the pack tests.
The three full-clone medians rose to 1615, 1940 and 2076 ms. Tools only took 810, 878 and 1073 ms.
All 24 restores passed. Only the 12 jobs that skipped the clone printed the new message.
The upgrade checkout and the failure cases gave the same results.

**Workflow compatibility.** Repeat with a generator and a locked Linux x64 build from `6b5ed09`.
Update the source and binary pins in the trial base. Sync both workflows. Run the five install commands offline.
Each installed binary passed `harness sync --check --fail-held` for all 11 outputs.
Four jobs restored only the tools. The upgrade job checked the full checkout and found no pending upgrade.

## Can workers reuse Go tools?

**Local evidence only (R-259).** A Go adopter spent 52 and 55 seconds installing tools in two parallel CI jobs.
A saved linter had the requested version, 2.15.0, but its compiler was Go 1.26.12.
The builder refused that file with Go 1.27.5 selected.

**Installer timings.** Use the Go pack pins at `33832b3`. Run the candidate helper separately with the
adopter installer at `2183859`. That older template cannot generate this setup on its own.
In separate fresh checkouts, time the normal installer alone and after restore.
Include the restore in the second time. Check three installer records and the scheduled-only skip in both runs.

| Local trial | Seconds per job | Result |
| --- | --- | --- |
| macOS ARM64, source install with warm caches | 8.811, 5.838, 5.799 | Three tools each time |
| Same host, restore and installer | 1.391, 1.420, 1.332 | Median 76% lower. All nine copies matched. |
| Emulated Linux x64, offline restore and installer | 1.670, 1.646, 1.631 | All nine copies matched. |
| Four simultaneous Linux jobs, separate checkouts | Untimed | All 12 copies matched one read-only image. |

The Mac used a local module proxy. Run order was source, restore, restore, source, source, restore.
The Linux tools were cross-built with Go 1.27.5 and cgo disabled. Inspect them on Linux before issuing a test digest.
A changed binary left no installed folder. The normal installer ran and failed with downloads disabled.
A fresh checkout recovered. The default Rust digest matched the previous helper on the same fixture.

**Generated workflow.** Follow the [Go image procedure](../../guide/ci-tools.md#reuse-go-tools) in a disposable copy.
Use the same candidate revision (`df15739`) for the helper, runner and pinned mirror.
Sync wrote two workflows. Four setup steps used one restore command.
On offline Linux x64 with Go already available, run the generated fast job's runner and tool restores.
The pinned runner reported the expected revision. The installer reused all three tools.
Configuration and all 11 generated files passed. This trial excluded the Go download and project gates.

Repeat the fault checks with `python3 -B -m unittest tools.test_go_tools tools.test_ci_tools`.
Measure the complete workflow on native Linux workers before estimating CI savings.
The times above exclude queueing, Go setup, runner installation and verification.

## Can an older runner rewrite a correct workflow?

**Local trial (R-260).** Use a disposable Go adopter checkout and both verified binaries.
Use `2183859` for the settings PR and `f8f9b68` for the workflows.
On emulated Linux x64 without network access, move the local default branch after each change.
Run `harness verify fast --step generated-drift` at each step.

| Checkout | Result |
| --- | --- |
| Settings PR | Both runners passed with the old trusted settings. |
| Settings merged | Both found two stale workflows. New branches share this gap. |
| Workflow PR | The new runner passed. The old one found two differences. |
| Plain sync with the old runner | Two workflows and the lock changed. The new runner failed again. |
| Clean repeat with the new runner | Both workflows, all 11 outputs and the upgrade check passed after merge. |

Prepare both diffs in a disposable checkout before the first merge. Keep the two reviews separate.
The [pinned command](../../guide/README.md#regenerate-with-the-pinned-runner) reduces operator error.
It cannot shorten a review queue or change what old binaries do.

On macOS, the development build at `f8f9b68` with local edits refused the held settings.
After the settings merge it produced the same diff as the Linux runner.
Repeat the CLI cases with `cargo test --locked --offline --test first_run pinned_sync` in `runner/`.
The live worker migration and timings remain open.

## Can repeated pack tests avoid source builds?

**Local trial (R-261).** Start with `e9436a6` and the candidate changes.
Use macOS ARM64, Rust 1.100.0 and Go 1.27.5. Run three fresh cases together.
Compare one source run with three [image runs](../../guide/ci-tools.md#repeat-the-rust-and-go-pack-tests).
Each duration includes project setup, tool checks and the planted failures.
Exclude the test executable build and image preparation.

| Case | Source, seconds | Image runs, seconds | First result, source to image median |
| --- | ---: | --- | ---: |
| Rust library | 107.26 | 10.31, 9.86, 10.47 | 101.58 to 3.54 |
| Rust subfolder | 106.94 | 10.32, 9.90, 10.62 | 101.51 to 3.86 |
| Go | 16.96 | 6.41, 6.02, 6.39 | 11.63 to 2.60 |

Use one test process per case. Give each a fresh temporary directory.
Keep the Cargo registry warm, use four build jobs and set release optimization to zero with LTO off.
Use a local Go module proxy for source builds. For image runs, disable the proxy.
Record each Cargo and Go install call. Refuse these calls during image runs.
The source cases started nine installs. Each repeat reused all nine tools.
In a separate single Rust install, Cargo spent about 21 seconds on deny, 9 on llvm-cov and 57 on nextest.

Compare the tier, exit code and ordered step names and statuses in each `gate.json`.
Each repeat matched all 15 reports. The 139 rows included 87 passes, 14 planted failures,
35 skips, one report and two deferred steps in the Go full run.
The skips include missing history and examples. The Go full run deferred the two CI checks.
These comparisons exclude log text and hosted timings.

**Faults.** A helper that returned success without copying files triggered three source installs.
The revised tests stopped before installation. An incomplete pair, relative path, missing image
and wrong digest also stopped the affected case.
On emulated Linux x64 without network access, a wrong Go digest allowed fallback with `--expect`
and stopped with `--require`. A fresh retry restored all three tools. Their bytes matched the image.

## Can both CI merges stay in sync?

**Local Git trial (R-262).** Start with `0c760e9` plus the candidate changes.
Run `cargo test --locked --offline --lib next_ci` in `runner/`.
Check the old pin before activation, the new pin after it, and both workflow contents.
Test a stale base, withdrawal, an extra owner change, a partial proposal and an obsolete binary fingerprint.

On macOS ARM64, replay a Go project snapshot with one candidate runner for all renders.
Use the same settings and workflow changes in both procedures.
Make the default binary switch explicit and refresh the initial lock before testing rollback.

| Procedure | Main between merges | Final main |
| --- | --- | --- |
| Change active settings first | Two workflow differences | Clean after regeneration |
| [Stage the proposal](../../guide/README.md#stage-a-ci-change) | Clean, including a new branch | Clean in both directions |

The staged trial checked the baseline and five states in each direction.
All 11 runs passed strict sync and generated drift. Each changed setup command stopped sync.
Omitting regeneration failed both workflows. Both regenerated pairs passed actionlint.
The final Git tree matched the normalized baseline.

The snapshot's two original runners predate this feature. This trial tested rendering with the candidate.
Repeat with two supported, independently built runner revisions on native workers before rollout.

## Can init change a parent repository?

At `2379949` on macOS ARM64, a suite trial used a temporary directory inside another checkout.
The pre-Git case found the outer repository. Its simulated person run set the parent's `core.hooksPath`.
The trial operator restored and verified the original unset value.

In `runner/`, check both the new cases and the existing behavior.

1. Run `cargo test --locked --offline --lib nested_init`. Expect `4 passed; 0 failed`.
2. Run `cargo test --locked --offline --lib commands::init::`. Expect `41 passed; 0 failed`.

The first three cases create disposable parents on branch `outer` with their own owner and CI setup.
Before the fix, the child inherited the branch and setup. The parent's Git config changed.
After the fix, the parent config matched byte for byte. The child used `main` and its own owner and CI.

The fourth case starts with a parent on `main` and an empty `child/.git` folder.
Git still finds the parent. Expect an error before any harness files appear.
Keep the checkout checks for existing projects and linked worktrees.

## Can two runner suites finish sooner?

**Proposed (R-264).** At `2379949` the [main fast job](https://github.com/malivix/agent-harness-template/actions/runs/49420829743)
took 95 seconds. Tests took 46 seconds. The library and `ci_base` were the two longest suites in a local run.
An exploratory macOS ARM64 run took 50.65 seconds serial and 36.45 seconds concurrent on average.
It reused one checkout and warm targets. Exclude that result from rollout decisions under [R-135](../../rulings.md).

Run the [trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#compare-runner-test-schedules). Use one checkout for the serial pair and
two more for the concurrent pair. Compare two separate Cargo calls in each schedule.
Start cold with serial then concurrent. Repeat warm in concurrent, serial, serial, concurrent order.
Record the revision, architecture, toolchain, processor count and target state.
Exclude fetching dependencies and reading the lists from command times.

Each suite must have the same unique test names in both checkouts. Require each listed name to pass once.
Reject ignored, filtered, failed, missing, extra or duplicate results. Reject concurrent calls with no overlap.
A local two-test Rust fixture exited zero with one test filtered out. The reader refused it and a planted failure
with exit 101. It accepted the repaired pair.

Keep required CI unchanged. These runs exclude the other suites and use independent build targets.
Measure the complete job before changing how CI runs tests.

## What if a preview lacks the repository name?

**Proposed (R-265).** The fast job trial used a valid two-parent preview and omitted `GITHUB_REPOSITORY`.
At `965aaf5`, the preview check accepted the event. The commits check could not select the PR head.
It counted the preview merge, asked for a rebase and failed after the build.

Run `cargo test --locked --offline --test ci_base queued_preview` in `runner/`.

| Case | Expected result |
| --- | --- |
| Installed runner, missing repository | Exit 4. Name the variable before writing a gate record. |
| Local crate, `invalid/repository/path` on review | Exit 4 before the base build. Omit the input value. |
| Valid repository, PR merged during the wait | Check the original PR commit. |

The format check cannot confirm the repository identity. Retain the event, parent and target history checks.

The Linux replay with the candidate runner stopped both invalid jobs before the base build.
Restoring `example/trial` let the original checkout pass the base and branch commit checks.

## Does the split help the fast job?

Keep the current schedule. In [trial one](https://github.com/malivix/agent-harness-template/actions/runs/49424597012)
and [trial two](https://github.com/malivix/agent-harness-template/actions/runs/49425178728),
the isolated pair saved 7.94 and 4.40 seconds cold on Linux x64. Both runs matched all 1,226 names.
The complete local job includes the other targets and reuses the branch build.

| Schedule | First job (s) | Repeat (s) | Mean (s) |
| --- | ---: | ---: | ---: |
| Current | 50.14 | 52.37 | 51.26 |
| Split | 51.90 | 54.68 | 53.29 |
| Eight test threads | 49.34 | 52.44 | 50.89 |

1. Use the tree at `965aaf5`, Linux ARM64, four CPUs, Rust 1.100.0 and an offline Cargo registry.
   Create a local PR preview that changes `runner/NOTES.md`. Use a merge with two parents.
   Set `GITHUB_EVENT_NAME=pull_request`, `GITHUB_REPOSITORY=example/trial` and `GITHUB_BASE_REF=main`.
   Set `GITHUB_REF=refs/pull/1/merge` and `GITHUB_SHA` to the merge ID.
   Point `GITHUB_EVENT_PATH` to a file with PR number 1, base ref `main` and the base and head commit IDs.
2. Start the clock before the fresh local clone. Use separate job folders and empty targets.
   Set `RUNNER_TEMP` to a fresh directory outside the clone. Point `GITHUB_PATH` and `GITHUB_ENV`
   to separate empty files there. Set `GITHUB_JOB=fast`. Run `python3 -I -B runner/ci-branch.py 480`.
   Prepend the directory from `GITHUB_PATH` to `PATH`. Export each assignment from `GITHUB_ENV`.
3. Run `harness tools install --skip-scheduled` and `harness verify fast --ci`. Stop the clock.
   Expect one base pass, six branch passes and one branch report of the passed commit check.
4. Run the table top to bottom, then bottom to top. Change only the test command in disposable copies.
   For eight threads append `-- --test-threads=8`. For the split use the following Cargo calls.

| Checkout | Arguments after `cargo test --locked --offline` |
| --- | --- |
| New clone with a separate target | `--lib` |
| Original, concurrent with the clone | `--bins --test '*'` then `--doc` |

All six runs matched the base commit check, seven branch rows and 29 test targets.
Both variations also reported `GATE-DIFF` for `runner-test`.
Each run had 1,386 passes and 41 ignored tests. Compare names, outcomes and ignore reasons by target.
The split paid for another build. The eight-thread difference was smaller than the variation between repeats.
These local times exclude the queue, worker setup and toolchain downloads. Host load varied.

## Did CI check the change before merge?

**Proposed (R-266).** On 2026-12-15, the trial covered the ten most recent first-parent merges of one private Go project.
For each final PR head, compare the CI attempt, `required` completion time, both checkout IDs,
preview parents and squash tree. Check the subsequent main run separately.

| Final PR attempt | Merges |
| --- | ---: |
| Private template clone failed before verification | 5 |
| Passed 292 seconds after merge | 1 |
| Passed before merge on a different base and tree | 1 |
| Passed before merge on the matching base and tree | 3 |

Six main runs passed, three failed and one was cancelled.
Two PR descriptions still said the clone failed when the final attempts had passed.
No PR link remained in the selected run records. The review used API responses and job logs.
It cannot establish independent review, agent questions, local checks or the state of each description at merge.
Keep the reporting goal open. Keep the project identifiers and logs private.

1. Run `python3 -B -m unittest tools.test_ci_checkouts tools.test_merge_record tools.test_probe_merge`.
   Expect `OK`. The two installed jobs must agree with the preview. Require the same mode after merge.
2. Repeat the [installed runner check](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#check-a-squash-with-an-installed-runner)
   before and after the next squash. Compare the printed totals with the actual step records.
3. For an earlier merge without a record, use `--installed --audit-merged`. Expect exit 1 if evidence is missing.

The original reader rejected the single installed pass. The new reader accepted that format on matching checkouts.
All ten audits returned 1. Five attempts failed, one had different parents, two had competing runs
and two lacked a PR link after the other checks. These are the first reasons reported.

## Can a report replace a pass without changing the total?

**Proposed (R-267).** On 2026-12-15, a local replay used two fast gate records from
`ffd72d5` and `6285858` on macOS. Both had six passes and one skip. Both checkouts included
untracked files. Use the rows as test inputs only. The trial generated the new line in memory.

| One change per copy | Copies | Reader result |
| --- | ---: | --- |
| Replace PASS with REPORT and keep the total | 12 | All 12 digests changed |
| Replace PASS with SKIP and keep the total | 12 | All 12 lines rejected |

1. Run `python3 -B -m unittest tools.test_ci_checkouts tools.test_merge_record tools.test_probe_merge`.
   Expect `OK`.
2. In a copy of the job log, replace a status or remove the line. Compare with the saved file and the trusted digest.
   Expect each comparison to fail. For an older run without the line, expect `rows unavailable`.
3. Next, compare the emitted statuses with the final gate rows on both runner paths.

A digest cannot establish that the job reported the truth.

## Does the runner show the saved statuses?

**Proposed (R-268).** On 2026-12-15, two local Git previews on macOS ran the whole fast tier.
Each printed three passes and one skip. Compare each final status with the saved gate.

| Runner | Gate passes | Reports | Skips | Commit check |
| --- | ---: | ---: | ---: | --- |
| Installed | 3 | 0 | 1 | PASS |
| Source build with a test base runner | 2 | 1 | 1 | REPORT-PASS |

1. In `runner/`, run `cargo test --locked --offline --lib --test ci_base step_results`.
   Expect `3 passed; 0 failed` and `2 passed; 0 failed`.
2. Check both jobs with the [merge reader](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#compare-step-results).
   Set the variables as in the guide. For source builds, run the first command before the squash and the second after it.

   ```sh
   python3 -I -B "$template/tools/probe_merge.py" "$PR" "$RUN" --checkouts --reviewed "$BASE" "$HEAD" --save "$FILE"
   python3 -I -B "$template/tools/probe_merge.py" "$PR" "$RUN" --checkouts --check "$FILE"
   ```

   Expect a digest before merge and `The squash tree matches the preview.` after merge.
   Check the two `rows` lines. Treat `unavailable` as missing step evidence.
3. Repeat with an installed runner on an adopter PR. The local fixtures cannot establish live adoption.

A local push trial added Git steps that selected only `docs/**`. A root file changed.
The runner kept all 272 gate rows at both 4096 and 4097 display bytes. The reader accepted the
4096-byte line. The runner omitted the 4097-byte line. With 1000 extra skips, all 1004 rows
remained in the gate. A broken agent map produced UNKNOWN and no success line.
This measures output size. The skipped programs did not run.

## Why did the runner restore miss?

**Proposed (R-269).** On 2026-12-15, an installed Go project had three successful jobs that reported a miss.
The logs did not identify the cause. The pinned install command ran in an isolated Linux x64 container
under emulation on macOS. It had a read-only template mirror and bundle, no network and no Cargo on PATH.

| Trial | Result |
| --- | --- |
| Directory or single file | Both restored the approved executable. The doctor check passed. |
| Three concurrent installs, three rounds | All nine matched the pin. Median install time was 0.961 s. |
| No setting, empty directory, wrong archive or relative path | Four misses. The fallback found no Cargo. PATH stayed unchanged. |
| Offline check with the same pins | Nine concurrent checks passed in three rounds. Each fault had a distinct code. |

1. Run `python3 -B -m unittest tools.test_ci_runner`. Expect `OK`.
   The [Linux install trial](../../../.github/workflows/linux-install.yml) also checks the staged runner against its pins.
2. Run the [offline check](../../guide/ci-tools.md#check-a-worker-before-ci) with a staged local archive.
   Expect exit 0. Point `HARNESS_RUNNER_DIR` at an empty directory in a test process.
   Keep the valid single file set. Expect exit 1 and `image-missing`.
3. Repeat with the approved settings on each authorized worker. Confirm the restore in fast, full and upgrade-check.

The local timing includes the template clone through the mirror and the install. It excludes tool setup and checks.
The emulated trial cannot establish a live speed gain or the reason for the original miss.

## When does an optional runner need Rust?

**Proposed (R-270).** On 2026-12-15, nine Go project jobs built the runner after a miss.
The median interval from the miss to the Cargo install message was 8.32 seconds.
This excludes the earlier Rust setup. The trial below measures a different environment.

| Trial | Result |
| --- | --- |
| Generate both workflows from the same project with the default settings | Both files matched the installed workflows byte for byte. |
| Enable delayed setup and parse both files | The four eligible jobs used the same restore and build commands. The scheduled checks and required job stayed unchanged. |
| Run three restores together, three times, in the R-269 container | All nine matched the pin. Median time was 1.124 seconds with a local mirror. |
| Repeat the four R-269 faults without Cargo | Each requested a build. Each build failed. PATH stayed unchanged. |
| Remove the copy on macOS with offline Cargo | The installed file matched the build from the pinned checkout. The doctor check passed. |
| Give a nine-second test build 2.5 seconds of the install limit | The build stopped after two seconds with exit 124. PATH stayed unchanged. |

On Unix, the local tests need Python 3.11 or later and `timeout` with the `-k` option.

1. In `runner/`, run `cargo test --locked --offline --lib rust_on_runner_miss`. Expect `test result: ok. 4 passed`.
2. Follow the [setup guide](../../guide/ci-tools.md#delay-rust-setup) in a disposable project.
3. Run `actionlint .github/workflows/ci.yml .github/workflows/scheduled.yml`. Expect exit 0 without diagnostics.
4. On an authorized worker, compare setup times with the copy present and absent.
   Confirm that the same gates run. A local command replay cannot prove the Actions conditions ran.

## Can tool checks take less time?

**Proposed (R-271).** A Go adopter spent 8 to 12 seconds installing tools in six CI jobs.
The local trial with warm Go caches took 5.642 seconds for a serial install.
Three concurrent builds followed by the installer took 5.078 seconds. Verified reuse took 1.271 seconds.
All nine trials produced the same three files. The parallel prototype wrote temporary hash records.
Keep the standard installer. The second trial changes only how the runner computes the tool digest.

**Paired trial, 2026-12-15.** Each time includes a verified restore and the normal installer.
The table gives medians for six pairs on ARM64. It excludes the compiler, runner setup and project checks.

| Worker and pack | Control at `f371aec` | Candidate |
| --- | ---: | ---: |
| macOS, Go 1.27.5 | 1.265 s | 1.031 s |
| macOS, Rust 1.100.0 | 1.505 s | 1.150 s |
| Offline Linux container, four CPUs, Rust 1.100.0 | 0.203 s | 0.097 s |

1. Run `cargo build --locked --offline --bin harness` in each runner folder.
   Expect exit 0 and `target/debug/harness`.
2. Select the same [Go image](../../guide/ci-tools.md#reuse-go-tools) or [Rust image](../../guide/ci-tools.md#use-the-image) for both builds.
   Set `pack`, `image` and `digest` to the pack name, folder and trusted SHA-256.
3. Alternate which runner goes first. Use a fresh project copy and the same compiler for each install.
4. Time the following commands together. Set `runner` to the executable and `template` to its checkout.

   ```sh
   python3 -I -B "$template/tools/ci_tools.py" --pack "$pack" "$image" --require "$digest"
   "$runner" tools install --skip-scheduled
   ```

5. Expect `restored three Go pack tools. Run the normal installer.` for Go.
   For Rust, expect `restored three Rust pack tools. Run the normal installer.`
   Expect three `already installed` lines and `lychee 0.24.2: skipped, only the scheduled tier uses it`.
   Compare each installed file and SHA-256 record with the image.
6. In `runner/`, run `cargo test --locked --offline --test no_vcs binary_digest_change` on Unix.
   Expect `test result: ok. 5 passed`. The cases include a replacement during the version command.

**Regression evidence.** Three tests failed before implementation. A later replay at `f371aec` added the fourth test.
It used the old text reader for binary output. All four tests failed. The binary case reported `missing SHA-256`.

These results apply to the measured workers. Test other systems before estimating whole-job savings.

## Can two tool sets share files?

**Proposed (R-272).** On macOS ARM64, four concurrent builds per pack staged two revisions.
The second revision added only a comment to `harness/tools.toml`. Each pack kept two distinct digests.

| Pack | Unique executable bytes | Correct restores | Wrong pins rejected |
| --- | ---: | ---: | ---: |
| Go | 88,064,038 | 4/4 | 4/4 |
| Rust | 117,562,176 | 4/4 | 4/4 |

1. Run `python3 -B -m unittest tools.test_ci_tools tools.test_go_tools`.
   Expect `OK`. The four new cases failed at `54b9ebc`. With one changed executable, expect four distinct files for two sets.
2. Use [the same store](../../guide/ci-tools.md#keep-two-tool-sets-during-an-upgrade) for two builds of each revision.
   Compare each printed digest with `--fingerprint` at `54b9ebc`. Expect three objects per pack for the comment change.
3. For each revision, try both the old and new helpers in fresh checkouts.
   With the matching folder and the other digest, expect `--require` to stop without an install.
   With the correct digest, run `harness tools install --skip-scheduled`.
   Expect three private files with matching SHA-256 records and three `already installed` lines.

This trial counts file contents once per inode. It excludes directory space, temporary copies and job folders.
It does not measure worker deployment or a change to CI duration.

## Can a Go test pass with a data race?

**Proposed (R-273).** Yes. Two goroutines wrote the same value.
The fast test passed. The full [race check](../../packs.md#check-go-tests-for-data-races) failed with the test name and `WARNING: DATA RACE`.
Moving the second write after the channel receive fixed it.

1. In `runner/`, run `cargo test --locked --offline --lib go_race_checks_each_module_in_full_only`.
   Expect `test result: ok. 1 passed`. Check the gate and quality row for both modules.
2. With Go 1.27.5, cgo and [verified tools](../../guide/ci-tools.md#reuse-go-tools), run
   `cargo test --locked --offline --test packs_e2e -- --ignored --exact tests::go`.
   Expect `test tests::go ... ok`. The test checks the normal test, the race log and the repair.
3. In a separate two-module trial, keep one test in each of `api` and `jobs`.
   Run `harness verify full --step go-race-api --step go-race-jobs`.
   Expect `2 passed, 0 failed, 0 unknown, 0 deferred, 0 skipped.` even on a docs-only branch.
4. Put the race in `jobs`. Repeat the command three times. Expect `FAIL      go-race-jobs` each time.
   Repair the test. Repeat step 3. Check both XML files per run and compare prior file hashes.

| Trial | Result |
| --- | --- |
| Before the change at `49266e2` | Missing full gate. The project reported `unknown step`. |
| Go pack on macOS and offline Linux ARM64 | Detected the race and verified the repair on both systems. |
| Two modules on macOS ARM64 | Three failures in the affected module. All ten reports kept their original hashes. |
| Upgrade of a Go project from `49266e2` | Local gates, quality rows and tool pins stayed unchanged. Two new defaults were available for review. |

The two-module run used warm build caches. A clean test took about 1.3 seconds per module.
This trial does not measure large repositories or show that untested paths are race-free.

**Nested modules (R-274).** With `go.mod` at the root, `apps` and `apps/api`, the first revision created only the root test.
Run `cargo test --locked --offline --lib nested_go_modules` in `runner/`. Expect `test result: ok. 1 passed`.
Both initial setup and a later Go pack addition now give each folder a fast test and a full race check.
A local full run caught a race only in `apps/api`. All three race checks passed after the repair.
Automatic placement does not extend below depth two. Check existing unit lists before upgrade.

## Can independent Go race checks finish sooner?

**Proposed (R-275).** On macOS ARM64, a [paired run](../../packs.md#run-independent-go-race-checks-in-pairs)
reduced the median time for full verification on twelve small modules.
Keep the default detector settings. With a write 150 ms after the main goroutine started to exit,
the default exit delay detected three races in three runs. A zero delay missed all three.

1. In `runner/`, run `cargo test --locked --offline --lib go_pairs`.
   Expect `test result: ok. 4 passed`. Before pairing, the first module timed out waiting for the second.
2. Use Go 1.27.5 and a warm build cache. Create twelve sibling modules, one passing test each.
   Give each module a `.golangci.yml` file with `version: "2"`.
   Use the Go pack with pinned tools and a docs-only feature branch.
3. Run the two [full commands](../../packs.md#run-independent-go-race-checks-in-pairs) in fresh copies.
   Use serial, paired, paired, serial order. Expect `28 passed, 0 failed, 0 unknown, 13 deferred, 0 skipped.`
   Compare test identities, JUnit counts, quality records and the ordered step IDs in `timing.json`.

| Check | Result |
| --- | --- |
| Median time, two runs per mode | Serial took 30.155 s. Paired took 21.758 s, down 27.8%. |
| Local full verification | Twelve race checks and twelve lint checks ran each time. Twelve advisory checks and the protected-file report were deferred. |
| Two modules on macOS and offline Linux ARM64 | With neither, first, second, both and neither module affected, the failure counts were 0, 1, 1, 2 and 0. All ten reports per system kept their hashes. |
| Cargo commands before and after the pair | After the first lookup, the test moved the Git folder. The second command reused the base answer (R-236). |
| Three local CI cancellation trials | After both test programs signaled startup, stopping the caller stopped both children. No run wrote a completed gate. |

These measurements cover independent fixtures. They do not predict hosted CI time or cover tests that share a service.

## Can local agents release a build lock?

**Proposed (R-276).** A CI log showed three consecutive Cargo lock waits after one Clippy timeout.
It used a runner from before [R-191](#can-one-ci-timeout-block-the-next-check).
The logs did not identify the lock holder. A local trial reproduced the sequence with one waiting command.

1. In `runner/`, run `cargo test --locked --offline --test ci_base supervised_local` on Linux or macOS.
   Expect five passes. Before the change, the worker held the lock after timeout and after caller exit.
   A cancelled verifier also waited for the checkout or ledger lock.
   Check that a cancelled waiter exits while the lock remains held. In a workspace, the next checkout stays untouched.
2. In a disposable Cargo workspace, use two independent packages. Give each a two-second local step
   with `cargo clippy --offline --locked -p <package> --all-targets`. Add one deferred step.
   In the first build script, signal startup and wait up to 12 seconds for a release file.
   In the second library, plant `compile_error!("SECOND_MARKER");`.
3. Name the steps `first`, `second` and `remote`. Run `harness verify fast --step first --step second --step remote`.
   Release the first build after the run.
   Repeat with `HARNESS_SUPERVISE_LOCAL=1` in a fresh copy. Repair the second library and repeat.

| Local trial on macOS and Linux ARM64 | First command | Second command | CI-only step |
| --- | --- | --- | --- |
| Default or previous build | Timeout | Timeout waiting for the build lock | Deferred |
| Supervised | Timeout | Reported the planted compile error | Deferred |
| Supervised after repair | Timeout | Passed | Deferred |

For the [interruption trial](#can-a-stopped-verifier-change-a-later-result), use a disposable copy of the probe.
Let the retry read its output after the bounded wait even if the old worker never writes.
Check the old worker's ready signal before interruption. Check the original and new file contents after each retry.
On macOS, the previous build read stale output after timeout and caller exit, both directly and through a workspace.
With supervision, all four retries detected the broken input. No late write occurred. Independent repairs passed.
A detached service or a stopped supervisor can still leave files behind. Keep R-166 isolation.

**Repeated waits.** In two private test builds, use one second as the lock limit.
Hold `.harness/ledger/ledger.lock` from another process. Run five failing steps with local supervision.
Count the wait messages. Release the lock and repeat. Check the five failures in each gate.

| Report | Lock held | Lock free |
| --- | --- | --- |
| Separate wait per entry | Six waits, 6.71 s | Six entries, 0.20 s |
| Shared wait, three trials | One wait, 1.18 to 1.66 s | Six entries, 0.20 s |

The real checkout and report limits remain 480 s each. A busy ledger can lose history after the wait expires.
The gate stays available. A free lock still permits a write after the report budget expires.

## Can a scheduled failure reach the team without Issues?

**Proposed (R-277).** Two private repositories failed an online link check.
Both jobs then failed to open an issue. Replay the last step with
`cargo test --locked --offline --lib scheduled_failure_reports` in `runner/`.

| GitHub setting | Run link in summary | Issue attempts |
| --- | --- | --- |
| Disabled, previous workflow | No | 1 |
| Disabled, new workflow | Yes | 0 |
| Enabled, new workflow | Yes | 1 |
| Failed read or missing value | Yes | 1 |

On macOS, parse the generated YAML and run its final script in Bash without a checkout.
Use three read-only settings from GitHub, two disabled and one enabled.
For each, simulate normal operation, a failed summary write, a failed settings read and a failed read plus a rejected issue.
Intercept issue creation. All 12 cases preserved the expected alert path.
A summary write failure produced a warning. A rejected issue kept its nonzero status.

The scheduled check still fails. No issues were sent. Check a hosted failure with Issues disabled
before relying on the summary. A cancelled job can stop before notification.

## Can an agent check private targets without another token?

**Proposed (R-278).** Use the [offline comparison](../../guide/acceptance.md#compare-github-links-offline)
on one repository at a time. Two scheduled jobs showed private HTTP 404s.
On macOS ARM64, repeat each comparison three times with the same Lychee 0.24.2 dumps.
Times include Python startup and Git. They exclude link extraction.

| Selected targets | Distinct blobs requested | Found | Unknown | Elapsed |
| --- | ---: | ---: | ---: | ---: |
| 216 in the first repository | 80 | 211 | 5 heading candidates | 166–209 ms |
| 27 in a second repository | 19 | 27 | 0 | 94–109 ms |
| 3 references to a branch | 0 | 0 | 3 | 61–66 ms |
| Same branch with an explicit incident pin | 1 | 3 | 0 | 94–100 ms |

Test in a disposable Git repository. Remove a target, reverse a line range and use a line beyond EOF.
All three must be broken. Remove a blob or use a missing commit. Both must remain unknown.
A planted batch response with a valid header and different content passed the first reader.
Recomputing the Git blob ID rejected it. A binary image with no NUL bytes also passed as text.
Check UTF-8 and control characters before counting lines. The image now stays unknown.
All 13 cases passed on macOS and emulated Linux x64.

This trial does not classify the full set of hosted errors. The earlier run exposed only a failure excerpt.
Keep the scheduled check in place. Compare the complete error list with the selected targets on a private worker.

## Can an agent trust a row number after a second extraction?

**Proposed (R-279).** Compare two Lychee dumps from the same commit, including repeated URLs.
Both pairs had identical URL counts. Compare each position before using the [replay command](../../guide/acceptance.md#replay-a-saved-link-report).

| Dump rows | Positions with different URLs | Heading check |
| ---: | ---: | --- |
| 1,862 | 916 | Row 704 moved to 726 |
| 347 | 98 | No heading in the selection |

The old probe printed identical results after swapping two invalid lines.
On macOS ARM64, select three repository mappings across both extractions.
All 18 exact replays reproduced the findings and exit codes. All six crossed replays rejected the wrong dump.
At 50,000 unknowns, a 1,039,100-byte report replayed in 165 ms. Removing the final byte suppressed all rows.

The 17 tests passed on macOS and emulated Linux x64. In a disposable checkout, the fast step skipped an unrelated edit.
Restoring the old probe produced four report findings. The current reader produced none.
Check the findings separately from the tier exit. No existing gate or deadline changed.

## Can a slow signal helper leave a test running?

Yes. With the old runner, an error from the first helper cancelled the second TERM request.
A test in a separate process group could keep its build lock after the runner died.
[R-281](../../rulings.md) keeps the second attempt if time remains. The step still fails.

1. In `runner/`, run `cargo test --locked --offline --test ci_base ci_timeout_`.
   Check both requests and the forwarding marker in the real process group.
   The next step must acquire the lock before the test releases the worker.
2. Run `cargo test --locked --offline --lib signal_helper`.
   Simulate a late first helper. Check both TERM requests, the final KILL and the error.
   Use the test clock to check that two 90 ms helpers leave at least 375 ms for forwarding.
   This covers a 175 ms delay plus two 100 ms quota periods.
3. For the load trial, use a disposable Linux ARM64 container with one CPU of quota per 100 ms.
   Prebuild one offline test. Run `cargo nextest run --locked --offline --no-tests=fail --retries 0` with nextest 0.9.152.
   Let the test record TERM and keep waiting on a second lock held by the fixture.
4. Confirm that the test owns the build lock in a different process group.
   Start the competing CPU loops only then. Use a one-second limit on each step.
   Count recovery only if the next step acquires the lock and the fixture can lock it again.
   Stop the loops and release any survivor after each run. Alternate binary order in each pair.

| Competing loops | Recovery at `29e3a4d` | Recovery with R-281 | Median time for both steps, old → new |
| --- | ---: | ---: | ---: |
| 8 | 3/6 | 6/6 | 1.90 → 1.95 s |
| 12 | 5/6 | 6/6 | 1.79 → 2.22 s |

All 24 first steps timed out. The extra wait runs only during group shutdown.

The first [hosted trial](https://github.com/malivix/agent-harness-template/actions/runs/49467199162)
failed with a fixed delay in the test. Keep that experiment outside the gate.
Use a shell that handles its second TERM after a 175 ms delay.
With twelve competing loops, the next step acquired the lock in 3/6 runs with a 250 ms pause
and 5/6 with a 500 ms pause. Both requests reached the shell in the remaining failure.
A fixed delay can exceed the available CPU time even after both helpers return.
Keep retries isolated under R-166. These trials cannot establish recovery on a shared production worker.

## Can a team locate all scheduled link failures?

On macOS, use the [scheduled CI command](../../guide/ci-tools.md#find-failed-links-in-a-scheduled-run)
with pinned Lychee 0.24.2. Add `--offline` to the step in a disposable repository.
Commit 307 Markdown links on alternate lines of one file. Cycle through seven missing local files.
Ignore the tool and output folders. Compare each line and column with the source.

| Runner | Locations in the console | Result |
| --- | ---: | --- |
| a258e42 | 17 of 307 | Failed |
| R-282, five runs | 307 of 307 each time | Failed each time |

The median focused run took 366 ms. One 149,890-byte report gave 1,913 bytes of positions and IDs.
A separate loopback trial returned two errors for one repeated 404 and one timeout.
Responses 200, 403 and 429 passed under the existing policy.
Next verify a hosted scheduled failure and compare the actual source positions with the checkout.
The location list cannot establish whether a private URL exists.

Repeat in an offline Linux ARM64 container with a SHA-256 Git repository.
The median of five focused runs was 63 ms. Add 25,000 tracked empty text files in 250 directories.
The median rose to 133 ms. Each of the ten runs failed with all 307 positions at the correct tree entry.
An uncommitted source edit kept the failure and suppressed the list.

## Do large link reports survive a copy?

Use Lychee 0.24.2 offline on macOS with Markdown from two pinned projects.
Use temporary Git trees with placeholders for other files. Map selected URLs to one missing local file.
Run the [focused scheduled check and local decoder](../../guide/ci-tools.md#find-failed-links-in-a-scheduled-run)
three times per case. Compare every path, result type, line and column with the original stdout.

| Project and selection | Positions | v1 bytes | Displayed bytes | Decoded |
| --- | ---: | ---: | ---: | ---: |
| A, all HTTP links | 4 | 163 | 163 | 4 |
| B, organization and local service links | 305 | 2,384 | 2,384 | 305 |
| B, all HTTP links | 757 | 5,274 | 3,700 | 757 |

Each check failed. The large case used v2. Grouping by column would take 5,811 bytes.
Storing only line differences with all columns would take 4,183 bytes.
The simulated responses measure report size and recovery. Actual HTTP outcomes remain unknown.

On offline Linux ARM64, repeat the decoder trial in SHA-1 and SHA-256 Git repositories.
Include a symbolic link, unusual names and repeated positions. Accept 4,096 bytes and 1,024 positions.
Reject one more byte or position. The decoder recovered all 206 valid lists.
It rejected 406 invalid cases with no stdout, including 200 edits and 200 cuts.
Verify a real hosted scheduled failure before relying on the copy path.

## First upgrade from an older runner

**Proposed (R-284).** Use a disposable Git clone of a Go project.
Give the old and target runners the same version. Use distinct binary pins.
Run the [two PRs](../../guide/README.md#upgrade-an-older-binary) with a local default branch and fresh topic branches.

| Trial | Result |
| --- | --- |
| Previous live settings change | Both generated workflows failed drift checks between merges. |
| Old runner at `2183859` | Rejected `[next_ci]` with exit 3. Accepted the inactive policy table. |
| Local replay of `b783621` | Strict sync, generated drift and check-harness passed at baseline, proposal, first merge, activation, second merge and a fresh branch. |
| Omit workflow generation during activation | Both workflows failed drift checks. |

Run `cargo test --locked --offline --lib runner_upgrade` in `runner/`.
Check a stale base, a branch-only proposal, a retained proposal and partial changes.
A fingerprint-only edit exposed a gap in the first implementation. Require an exact match for any change to trusted settings.
The local replay measures generation. It does not prove a hosted rollout.

## Go tools and Lychee in one job

**Proposed (R-285).** Run the [combined restore](../../guide/ci-tools.md#restore-go-tools-and-lychee-together)
in a fresh Linux x64 checkout. Keep the full installer. Reject partial Go images and any change to a previous install.

Local trial on 2026-12-15 with Linux x64 emulation, no network, runner and helper baseline `a031b9e`,
Go 1.27.5 and adopter settings at `40cf960`. The candidate changed the helper only.
Use `python3 -B -m unittest tools.test_ci_releases -k go` for the synthetic cases.

| Input | Result |
| --- | --- |
| Original scheduled setup | Staged Lychee. The installer needed Go sources. |
| Three combined restores | All four tools passed the installer in 1.66 to 1.72 seconds per run. |
| Four concurrent checkouts | Valid inputs gave four tools. A missing Go image and a stale digest each gave Lychee only. A missing release gave the three Go tools. |
| Existing tools, then a fresh checkout | Refused a second restore in each used checkout. All four tools passed in the fresh retry. |

The result measures setup only. Check on a hosted worker with the image and a separate digest.
Repeat with a real source fallback and the scheduled link check before deployment.

Use the guide entry in the shared setup list. Render both workflows with the pinned runner.
The four generated commands passed actionlint. With a matching digest, fast, full and improve verified three tools each.
Scheduled verified four. Without the file, all four selected the source installer.
A malformed digest stopped all four before installation.
A forced exit before the final rename left one private temporary folder and no published tools.
The next restore in that checkout passed the installer.

## Can a pass hide review notices?

**Proposed (R-286).** On 2026-12-15, two installed full jobs in a private Go project showed zero REPORT findings.
The passing `protected-diff` step listed one notice in the first job and four in the second.
Replay the logs in memory. Keep the step line and pass totals fixed. Compare the fields for the saved record.

| Change | Trials | Detected at `00dadb6` | With R-286 |
| --- | ---: | ---: | ---: |
| Remove the notices | 2 | 0 | 2 |
| Change one path, reason or remedy | 15 | 0 | 15 |
| Reverse four rows | 1 | 0 | 1 |

A source job without notices kept the same fields. The old reader failed all three new tests.
The 100 checkout and merge tests passed on macOS ARM64 and in an offline Linux x64 container.

1. Run `python3 -B -m unittest tools.test_ci_checkouts tools.test_merge_record tools.test_probe_merge`. Expect `OK`.
2. Compare the [two counts](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#compare-step-results) with the full log. Check the original file if the list exceeds ten rows.
3. Save a record before the next squash. Check the file and digest after merge. Keep missing PR links unconfirmed.

The replay checked the record fields. It cannot establish that the job printed every finding or that anyone reviewed the files.

## Can the probe select the run?

**Proposed (R-287).** All 20 automatic selections matched manual selection. Three squashes had enough evidence for confirmation.
On 2026-12-15, the [merge probe](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/guide/ci-tools.md#select-a-ci-run) checked ten template squashes and ten from a private Go project.
The trial omitted the run ID, then replayed the same GitHub responses with the original IDs.

| Evidence | Cases | Result with either selection |
| --- | ---: | --- |
| Matching file | 3 | Confirmed |
| File lacks a digest for visible review notices | 7 | Unconfirmed, `record-notices` |
| Installed runner, no saved file or live PR link | 10 | Unconfirmed, `record-run-link` |

At most three comparisons ran at once.
The median comparison took 5.28 s. The additional history request took 0.48 s at the median.
The trial driver first expected two history reads even on a record mismatch.
Repeat those seven cases with one expected read. A mismatch stops the probe before confirmation.

At `00dadb6`, all ten files matched the narrower record format.
At `97dc96a`, seven no longer matched. Never reconstruct a missing digest from a later job.
A saved record cannot establish an independent review.

1. Run `python3 -B -m unittest tools.test_ci_checkouts tools.test_merge_record tools.test_probe_merge`.
   Expect `OK`. The previous CLI required a run ID. Review also found a padded event and noninteger run numbers that passed.
2. Put a newer failed run ahead of a success. Reverse the order. Both saves must fail.
3. Start another run during log collection. Check for an error and no file.
4. Save on an open PR after review. Compare both the file and digest after merge.

## Which commit did the agent check?

**Proposed (R-288).** Commit before collecting final Git evidence.
The old delivery guide put verification before staging. A staged pass cannot identify the final commit.
The [guide](../../../template/.agents/skills/ship-a-change/SKILL.md) keeps the early check even without a hook.
Reuse a complete result only for the same clean commit and unchanged inputs. Repeat disputed checks.
Keep one file. [Splitting it](../../research/measurement/results/2026-12-13-delivery.md#why-keep-one-file) cost both clients extra reads.

| Whitespace words on macOS | 59f8f7a | Trial |
| --- | ---: | ---: |
| Start of file through Reporting | 1,098 | 990 |
| Full guide | 2,115 | 2,076 |
| Core Markdown | 42,347 | 42,308 |

Cargo checks now follow Reporting. The first count assumes the reader needs no conditional sections.
All three shell blocks stayed identical. Token cost and time remain unmeasured.

<details>
<summary>Words and bytes by section</summary>

Split before each second-level heading. Count each heading with its section.

| Section | Words before | Words after | Bytes before | Bytes after |
| --- | ---: | ---: | ---: | ---: |
| Header | 25 | 25 | 150 | 150 |
| Start | 85 | 84 | 561 | 571 |
| Check and deliver | 479 | 405 | 3,238 | 2,782 |
| Test reports | 96 | 88 | 628 | 573 |
| Merge | 210 | 197 | 1,326 | 1,256 |
| Reporting | 203 | 191 | 1,378 | 1,310 |
| Cargo checks | 0 | 120 | 0 | 835 |
| Restored Python inputs | 214 | 193 | 1,481 | 1,337 |
| Interruption | 85 | 86 | 598 | 610 |
| Disputed checks | 389 | 365 | 2,590 | 2,477 |
| Restored Cargo inputs | 329 | 322 | 2,428 | 2,374 |
| Total | 2,115 | 2,076 | 14,378 | 14,275 |

</details>

1. Run `python3 -B tools/probe_gate_reports.py`. The old installed guide failed the order check.
   Remove one instruction per copy. Test the early check, staging, commit, failing evidence, clean commit, unchanged inputs, review, head match and required CI.
   All nine failed. These checks cover wording and order. They cannot establish agent behavior.
2. Run `python3 -B tools/probe_template.py`. Count words with `len(text.split())`.
3. Install core with Git and without Git. Compare each fresh guide with an upgrade from `59f8f7a`.
   Both matched. Edit each old guide and repeat. Both edits survived beside a new `.harness-new` copy.
4. Give a fresh reader a staged pass and unrelated edits. The reader required a clean run for the final commit.
   Repeat with both clients before drawing conclusions about delivery time.

## Can jobs share a runner download?

On Apple ARM64, we tested `b0c819d` before and after the cache changes in `12327ef`.
Four parallel jobs requested one archive from a local test double.
Before the change they made four requests. With the worker cache they made one.
A later hit worked offline. A corrupt entry caused a new download.
A wrong executable fingerprint prevented installation and cache publication.
Reproduce with `python3 -B -m unittest tools.test_ci_runner.RunnerCache`.

On Apple ARM64, restoring a local 7.7 MiB archive took 0.144, 0.148 and 0.169 seconds.
This includes Python startup. It excludes network and queue time.
The owner still needs to verify and publish a trusted build for public use.

## Does the branch build path matter?

Local trial at `b0c819d` on Apple ARM64 with Rust 1.100.0 and sccache 0.10.0.
Use a disposable checkout, a private disk cache and a new server per build.
Set `CARGO_INCREMENTAL=0`, `SCCACHE_DIRECT=false` and an empty `CARGO_TARGET_DIR` before each run.
From `runner/`, run `cargo build --locked --offline --bin harness --profile harness-ci`.
Use `RUSTC_WRAPPER=sccache` after the control. Read `sccache --show-stats` after each build.

| Trial | Seconds | Rust hits / misses |
| --- | ---: | ---: |
| No wrapper | 11.124 | n/a |
| First fill | 11.783 | 0 / 36 |
| Fresh target, same path | 3.267, 3.328 | 36 / 0 each |
| Separate trial, change target path | 14.740 | 0 / 36 |
| Repeat at a fixed path after filling it | 3.475 | 36 / 0 |

All successful builds produced the same SHA-256. A same-size edit to the first line of
`src/lib.rs` with the same modification time inserted `compile_error!("cache_fault");`.
Cargo reported the marker, returned 101 and left no executable. Restoring the file gave
36 hits and the original binary. These times exclude queueing, network and server startup.
The second trial ran alongside tests. Compare hit counts across trials. Measure R2 separately.

## Can an older worker run the package?

The [ARM64 Ubuntu build](https://github.com/malivix/agent-harness-template/actions/runs/49514143474)
at `2291511` passed both pins on Debian 12. Startup failed because the worker lacked glibc 2.39.
Do not distribute those Linux artifacts.

For a local trial, Rust 1.100.0 on Apple ARM64 built the same source for `aarch64-unknown-linux-musl`.
The Debian 12 container used Rust 1.100.1 for the packager host check. This trial cannot establish build provenance.
With the proposed packaging changes, a fresh core project ran all five generated install commands
without network access. The worker used a read-only mirror and a local archive.
Four tools-only restores took 0.095–0.101 s. Upgrade took 1.818 s.
All five executables reported the pinned revision. Removing the archive stopped setup.
Check the native workflow builds on target workers before publication.

## Versioned distribution

The owner requested standard tags, GitHub releases, reusable binaries, resources and a public repository boundary.
This work covers the root instructions, release and installation docs, version files, manifests, CI workflow,
download and packaging helpers, configuration, sync, tests and generic examples.
Keep publication separate from PR builds. Verify five tag artifacts, a clean installation, the published downloads
and the generated installer. Keep hosted CI independent of private infrastructure.
