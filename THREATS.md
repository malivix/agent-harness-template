# Threats

Status: Proposed
Owner: agent
Date: 2026-12-23

T-01 to T-09 and T-13 cover the runner. T-10 to T-12 cover the Python helpers in `tools/`.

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

**A change hides a removed test or takes out its check, or a concurrent job shares a temporary folder** (tampering, denial of service).

- Control: `test-integrity` names each test and assertion that a change takes away, and `test-lists` compares the names that the lister prints. A skipped comparison is reported and hides no finding. A part of the project that loses its only test step fails the run, and so does a test step whose crates have no test left. A test step that stays in `harness/gates.toml` but is switched off, for example with `uses`, is named only as not set up. Each base build and inventory reserves its own folder, and the runner removes only that one.
- Code: [test_integrity.rs](runner/src/checks/test_integrity.rs), [test_lists.rs](runner/src/checks/test_lists.rs), [lost_tests.rs](runner/src/commands/verify/lost_tests.rs), [no_tests.rs](runner/src/commands/verify/no_tests.rs), [base_run.rs](runner/src/commands/verify/base_run.rs), [inventory_checkout.rs](runner/src/checks/inventory_checkout.rs)
- Test: [ci_base.rs](runner/tests/ci_base.rs), [tests.rs](runner/src/checks/test_integrity/tests.rs)
- Open: a list cannot prove that a test ran. The removal of a step whose command does not say that it runs tests is only a warning. After an interruption, discard the worker.

## T-07

**A second writer changes files during a staged check** (tampering).

- Control: the runner reads the hook's index, checks files that differ in a private checkout without hooks, and compares the tree and head again at the end.
- Code: [staged.rs](runner/src/git/staged.rs)
- Test: [first_run.rs](runner/tests/first_run.rs)
- Open: the check can miss a temporary edit and can see ignored files. A local pass does not replace CI.

## T-08

**The text of a run prints private text, starts a CI command or shows a report as a pass** (information disclosure, tampering).

- Control: one module writes every line. It removes control characters and line breaks from the text of tools and file names. The last line counts typed results and names what only warns or did not run.
- Code: [message.rs](runner/src/message.rs), [clean.rs](runner/src/message/clean.rs)
- Test: [tests.rs](runner/src/commands/verify/text/tests.rs)
- Open: the output quotes the last lines of a failed program and names IDs and units, so keep private data out of them.

## T-09

**A branch chooses where the runner comes from, or adds a step to the workflow** (tampering).

- Control: each key that names a source, a command or a path comes from the merge base, `install_harness` too. From the branch come only a version number, a full commit ID, a digest and a yes or no, each in a checked form. A value that would add a line to the workflow is refused.
- Code: [trusted.rs](runner/src/config/project/trusted.rs), [pins.rs](runner/src/config/project/pins.rs), [project.rs](runner/src/config/project.rs)
- Test: [trusted.rs](runner/src/config/project/trusted.rs), [pins.rs](runner/src/config/project/pins.rs)
- Open: a pull request can pick another commit of the trusted template, also an older one with a known fault. It can also edit the workflow file itself; only a code owner review stops that. A matching digest does not say who built the binary. Review the values before the merge.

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

**Changed code of `harness verify mutants` deletes files, sends data away or never ends** (tampering, information disclosure, denial of service).

- Control: build and tests run in a sandbox of the system. They write only in a copy below the cache folder, reach no other computer and stop no program outside. The runner itself follows no link when it writes or deletes in the copy. Home, Git settings and temporary files point into the copy, and variables pass by a list of names. On Linux the program has no rights over the mounts and is not root, and the socket files of servers that ran before are covered. A trial before the first change must fail to write and connect outside, or nothing runs. Each change has a time limit, each file a size limit.
- Code: [sandbox.rs](runner/src/mutants/sandbox.rs), [room.rs](runner/src/mutants/room.rs), [guarded.rs](runner/src/adapters/overlay/guarded.rs)
- Test: [tests.rs](runner/src/mutants/sandbox/tests.rs), [mutants.rs](runner/tests/mutants.rs)
- Open: memory has no limit. On macOS a program that calls `setsid` can outlive the run. It stays in the sandbox. Localhost is closed there, but a test that fails or skips without it is asked again with localhost open, and Stryker always gets it. The code can then reach a server of the user, such as a local database. On macOS the code can also ask a service of the system for something (`launchctl`, `osascript`). It can read what the user can read. On Linux a server is in reach of a test program when it makes its socket file while that program already runs, or when it opened its socket by a relative path. The Linux sandbox passed tests in an arm64 container and on a GitHub-hosted Ubuntu worker. The hosted run tested Rust projects.
