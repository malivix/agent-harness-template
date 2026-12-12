# A faster first check and safer upgrades

**Result.** Each of four small Rust projects reached a passing test in less than three minutes.
All four detected the fault in less than three seconds. A full installation still takes longer.
The [six goals](../../research/measurement/2026-12-10-good-version-plan.md) remain open.

## First check

Build the runner from this branch. In a new project, use these commands after `harness init`.

```sh
harness tools install --tier fast
harness verify fast
```

Check the test row in the run record. For a change to one test, repeat its step with `harness verify fast --step <id>`.
Run `harness tools install` for the complete setup. Then use `harness doctor`. Keep the normal checks for delivery.

The installer uses the same pins, source checks and installed file records.
It defers some tools for later tiers. See [tool selection](../../packs.md#tool-selection) for scripts and worktrees.
The default command, CI jobs, thresholds, permissions and hooks have no changes.

## Rust measurements

The [earlier trials](2026-12-12-pack-integration.md#installation-trials) installed the full tier's tools as well.
Two default Rust builds exceeded 600 seconds. The workloads and concurrency differ. Do not infer a speed ratio.

The new trials ran in table order on one host. Each used a fresh project and six Cargo jobs.
The host had a registry cache. Each project started with one library, one test and no installed project tools.
Only `cargo-nextest` went into the project tool folder.

| Library | Cargo build | Tool installation (s) | Start to first pass (s) | Detect fault (s) | Repeat installer (s) |
| --- | --- | ---: | ---: | ---: | ---: |
| Root | Reduced | 158.80 | 165.02 | 2.18 | 0.47 |
| Root | Normal | 153.78 | 155.47 | 2.11 | 0.21 |
| Subfolder | Reduced | 130.46 | 132.83 | 1.50 | 0.36 |
| Subfolder | Normal | 113.15 | 114.67 | 1.05 | 0.15 |

The first pass includes project creation, the first Git commit, initialization, tool installation and verification.
It excludes the runner build. The test row had to pass. Then a wrong expected sum had to fail the named test.
The last column measures the version and hash check on the installed tool.

The reduced build used `CARGO_PROFILE_RELEASE_OPT_LEVEL=0` and `CARGO_PROFILE_RELEASE_LTO=false` for tool installation only.
The normal build always ran second. Cache state and host load can affect the result. Keep normal optimization.
Cargo reported withdrawn package versions in the pinned tool's lock file. The trial retained the lock and pins.

These times describe the first implementation with template `cf8b55a`.
The later worktree and script fixes do not change the selected Rust pins.
A first run without a merge base skips checks that require history. No trial measured CI.

## Other projects

The next trials used the revised installer and local package caches.
Each started with a passing sum test. A change from addition to subtraction had to fail the project's test step.

| Project | Start to first pass (s) | Detect fault (s) | Tool packages installed |
| --- | ---: | ---: | --- |
| JavaScript with npm | 1.63 | 0.65 | None |
| Go | 2.51 | 0.77 | gotestsum |
| Python | 2.58 | 0.42 | mypy, pytest, ruff |

The first Python experiment stopped before verification. Its expected file list omitted helper programs from mypy and pytest.
The repeat checked all eight executables. The runner and the project stayed the same.
These samples do not represent large projects or uncached downloads.

## Upgrades and text

The [first archive trial](../../research/measurement/2026-12-12-project-review.md) required two manual repairs.
The current preview lists both documents as `leave-linked`. Both files kept their original bytes after two upgrades.
The unrelated document disappeared. A separate test dropped a linked document one version after the referring note left the lock.
The note still kept its target. A read error stopped another trial before removal.
See [upgrade limits](../../design.md#d-3-upgrades-use-a-lock-file-not-copier) for file moves and generated text.

| Word count | Before | After |
| --- | ---: | ---: |
| Core installation, 54 Markdown files | 38,865 | 38,526 |
| Standards | 29,400 | 29,065 |
| Quality measures | 7,916 | 7,645 |
| Harness reference | 4,627 | 4,563 |

All 268 table lines in the measure catalogue stayed identical.
Both standards kept their headings, link destinations, rule IDs and status markers.
One harness table entry changed to explain when a pinned program takes precedence.
Two upgrades preserved a local edit to the measure catalogue. Each supplied the new text in a separate `.harness-new` file.
The prose scan cannot verify dictionary meanings or certify ASD-STE100 compliance.

## Second instruction comparison

Two fresh agents fixed a report that lost a build when two projects shared a run ID.
Both had the same tools, project, tests and request. Only the instruction map and its managed source differed.

| Map | Words | Approximate seconds | Calls | Owner questions |
| --- | ---: | ---: | ---: | ---: |
| Short | 151 | 60 | 8 | 0 |
| Installed | 543 | 45 | 7 | 0 |

Times and calls came from the agents. Both added a test that failed on the original code.
Each solution passed six independent inputs twice, including retries, duplicate IDs and ambiguous string concatenations.
Neither changed the inputs. Both reported the skipped history checks and the CI check.
Keep the current map. The [first comparison](2026-12-12-pack-integration.md#agent-instructions) and this one were pilots.
Neither counts toward the planned three-way study.

## Short repeat

From the repository root, build the local binary once. Repeat the affected command first.

```sh
(cd runner && cargo build --locked --offline --bin harness)
(cd runner && cargo test --locked --offline --test install_tier)
(cd runner && cargo test --locked --offline --lib -- retained_tests preview_reports_a_lock preview_names_file_moves init_offers_a_short)
python3 -B tools/probe_template.py
python3 -B tools/probe_feedback.py
```

For the older archive, follow the [repeat procedure](../../research/measurement/2026-12-12-project-review.md#how-to-repeat-the-checks).
Run the required verification tiers before delivery.

## Next experiments

The [reference study](2026-12-12-reference-scope.md) reports the first comparison and its limits.

1. Measure the smallest set of reference sections for installation, a failed test and an upgrade.
   In a disposable copy, move only material the tasks do not need. Compare each rule ID, link, decision and missing instruction.
   Keep the full source available. Reject a smaller version if it loses a required check or changes authority.
2. Repeat a first installation on a host without a registry cache. Reverse trial order. Include the runner build separately.
   Repeat with a mixed Rust and TypeScript project. Check the tools called by its npm scripts.
3. Continue the planned reviewer and instruction comparisons on fresh cases. Record unsuccessful attempts, calls and owner questions.
   Keep selection separate from evaluation.
4. Test delivery in an authorized project. Count the first CI result, actual owner contacts and contradicted reports.
   Keep the [single owner decision](../../owner-queue.md) for merge.
