# Threats

Status: Proposed
Owner: agent
Date: 2026-12-23

T-01 to T-09 cover the runner. T-10 to T-14 cover the Python helpers in `tools/`.

In CI, use disposable workers without other credentials and with one writer; most controls assume this. Update the entry when you change a control.

## T-01

**A changed program, test list or version command reads the review token or a private value** (information disclosure).

- Control: the runner removes `GH_TOKEN` from programs, test lists, tool downloads, probes and worktree setup. `env_passthrough` of a step takes exact names only. The worktree setup command comes from the default branch. Lockfile errors omit Git output, and the timing line shows positions instead of unit names.
- Code: [run_step.rs](runner/src/verify/run_step.rs), [tools_install.rs](runner/src/commands/tools_install.rs), [workon.rs](runner/src/commands/workon.rs)
- Test: [no_vcs.rs](runner/tests/no_vcs.rs), [install_tier.rs](runner/tests/install_tier.rs), [workon_cli.rs](runner/tests/workon_cli.rs)
- Open: built-in checks can inherit the parent environment. Settings cannot isolate arbitrary code.

## T-02

**A build, test or version command keeps a pipe open, ignores termination or starts another process group** (denial of service).

- Control: each command has a deadline that also covers its Git queries, downloads and output. Output is limited. Success needs closed streams and an exit in time. In CI the runner stops the original process group.
- Code: [child.rs](runner/src/child.rs), [listing.rs](runner/src/verify/run_step/listing.rs), [cancellation.rs](runner/src/verify/cancellation.rs)
- Test: [ci_base.rs](runner/tests/ci_base.rs), [install_tier.rs](runner/tests/install_tier.rs)
- Open: a detached worker can survive. Repeat the run in an isolated folder.

## T-03

**A cache writer supplies another binary with the same version** (tampering).

- Control: for a `binary` pin, the runner compares the file with the project's SHA-256 before and after the version command. A failed download removes the partial file.
- Code: [tools.rs](runner/src/config/tools.rs), [pins.rs](runner/src/commands/verify/pins.rs), [sha256.rs](runner/src/hash/sha256.rs)
- Test: [no_vcs.rs](runner/tests/no_vcs.rs), [install_tier.rs](runner/tests/install_tier.rs)
- Open: a Cargo source build has no fixed digest. A writer can replace a file after the check.

## T-04

**A review comment replaces a required check, or a pull request plants build output for later runs** (denial of service, tampering).

- Control: comment runs have their own group and job name. A dismissed review starts a new check. `required` needs both tiers. Only a passing push to the default branch saves the build cache. Cache paths stay in the checkout and accept a fixed character set.
- Code: [ci.rs](runner/src/sync/ci.rs), [ci-branch.py](runner/ci-branch.py)
- Test: [ci.rs](runner/src/sync/ci.rs), [dogfood.rs](runner/tests/dogfood.rs)
- Open: the owner sets the required checks on the forge. A branch controls its own build script.

## T-05

**A worker overwrites a test report, hides a failed attempt or prints a false location** (tampering).

- Control: `{junit}` and `{nextest-junit}` give each run a new folder. The reader rejects links, keeps the exit status, counts every failed attempt and compares the nextest totals with the cases.
- Code: [junit.rs](runner/src/commands/verify/junit.rs), [generic.rs](runner/src/parsers/generic.rs), [test.rs](runner/src/parsers/test.rs)
- Test: [no_vcs.rs](runner/tests/no_vcs.rs), and the unit tests in both parsers
- Open: a fixed `report` path can hold an old result (OQ-010). A test that is missing from the whole report goes undetected. Nothing proves who wrote the file.

## T-06

**A change hides a removed test, or a concurrent job shares a temporary folder** (tampering, denial of service).

- Control: the runner rejects a test list with repeated names, wrong totals or unknown states (R-245). A skipped comparison is reported and hides no finding. Each base build and inventory reserves its own folder, and the runner removes only that one.
- Code: [test_integrity.rs](runner/src/checks/test_integrity.rs), [test_lists.rs](runner/src/checks/test_lists.rs), [base_run.rs](runner/src/commands/verify/base_run.rs), [inventory_checkout.rs](runner/src/checks/inventory_checkout.rs)
- Test: [ci_base.rs](runner/tests/ci_base.rs), [tests.rs](runner/src/checks/test_integrity/tests.rs)
- Open: a list cannot prove that a test ran. After an interruption, discard the worker.

## T-07

**A second writer changes files during a staged check** (tampering).

- Control: the runner reads the hook's index, checks files that differ in a private checkout without hooks, and compares the tree and head again at the end.
- Code: [staged.rs](runner/src/git/staged.rs)
- Test: [first_run.rs](runner/tests/first_run.rs)
- Open: the check can miss a temporary edit and can see ignored files. A local pass does not replace CI.

## T-08

**The CI status line prints private text or shows a report as a pass** (information disclosure, tampering).

- Control: the line uses typed results. It replaces unit names and long IDs with positions, and it is left out when it does not fit.
- Code and test: [step_results.rs](runner/src/commands/verify/step_results.rs), [ci_base.rs](runner/tests/ci_base.rs)
- Open: a step ID can appear in the log, so keep private data out of IDs. The line does not prove that a step ran.

## T-09

**A branch installs an unreviewed runner or applies part of an old proposal** (tampering).

- Control: pins come from the merge base. An upgrade must match the starting revision and every proposed value, and add nothing else.
- Code: [runner_upgrade.rs](runner/src/config/project/runner_upgrade.rs), [next_ci.rs](runner/src/config/project/next_ci.rs), [trusted.rs](runner/src/config/project/trusted.rs)
- Test: [runner_upgrade.rs](runner/src/sync/tests/runner_upgrade.rs)
- Open: a matching digest does not say who built the binary. Review the values before the merge.

## T-10

**A cache writer replaces a tool in a worker image together with its hash record** (tampering).

- Control: the helper compares private copies with a digest from a separate trusted file and ignores records beside the tools. Only a trusted builder writes the store, and jobs mount it read-only.
- Code: [ci_tools.py](tools/ci_tools.py), [bounded_output.py](tools/bounded_output.py)
- Test: [test_ci_tools.py](tools/test_ci_tools.py), [test_go_tools.py](tools/test_go_tools.py)
- Open: a compromised builder, compiler, host or workflow.

## T-11

**A cache writer replaces a release archive and its checksum, or a project changes a pin** (tampering).

- Control: the URLs and both hashes come from the pinned template. The helper hashes the archive before it unpacks one file, then checks the executable. It never runs a download. A miss leaves the tool to the normal installer.
- Code: [ci_releases.py](tools/ci_releases.py), [ci_releases.toml](tools/ci_releases.toml), [plan_ci_releases.py](tools/plan_ci_releases.py), [linux-install.yml](.github/workflows/linux-install.yml)
- Test: [test_ci_releases.py](tools/test_ci_releases.py), [test_plan_ci_releases.py](tools/test_plan_ci_releases.py)
- Open: a hash does not prove how the publisher built the tool. The planner's patch can contain project data, so keep it local.

## T-12

**A cache writer or an earlier job replaces the runner that grades the project** (tampering).

- Control: CI checks the clone commit. It compares a private copy, with its revision, OS and CPU, against the reviewed digest before installation. An archive is hashed before it is unpacked. The install folder is created new, never reused.
- Code: [ci_runner.py](tools/ci_runner.py), [ci.rs](runner/src/sync/ci.rs), [ci-install.sh](runner/ci-install.sh)
- Test: [test_ci_runner.py](tools/test_ci_runner.py)
- Open: the digest does not prove the source. A source build trusts the worker's compiler cache.

## T-13

**A changed gate record holds false counts or private text** (tampering, information disclosure).

- Control: the reader checks counts and totals, and its summary leaves out private text.
- Code: [report_gate.py](tools/report_gate.py)
- Test: [test_report_gate.py](tools/test_report_gate.py)
- Open: none recorded.

## T-14

**A partial clone or a misleading fragment makes a dead private link look valid** (false evidence).

- Control: the probe disables replacements, lazy fetch and transport, and recomputes each blob ID. It prints only counts, row numbers and fixed reasons.
- Code: [probe_git_links.py](tools/probe_git_links.py)
- Test: [test_probe_git_links.py](tools/test_probe_git_links.py)
- Open: the result covers only the URLs in the supplied list. Keep that list and the clone private.
