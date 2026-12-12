# Language pack trials and next steps

The local integration combines [PR 32](https://github.com/malivix/agent-harness-template/pull/32) at `d9c5c24` with the [feedback work](2026-12-12-feedback.md).
The source branches have no changes. The [six acceptance goals](../../research/measurement/2026-12-10-good-version-plan.md) still apply.

## What changed

| Fault before the change | Control and result after the change |
| --- | --- |
| The last command in a pipeline could hide a test failure. | A known failed summary fails the step. The healthy summary passes. A message without a count gets a note. |
| A compiler step missed module files and JavaScript. | Both TypeScript steps select each of eight input extensions. A document alone does not select them. |
| A shared input changed. Both unit checks skipped. | Both programs run for the shared change. A local change selects only its unit. |
| One unit lost its only check. Its sibling hid the loss. | The report identifies the affected unit. The controls include folder globs and an explicit root directory. |
| Two units got the same name. Root Rust checks lost their package list. | New unit names are unique in the sample. Either installation order keeps Cargo. An explicit provider stays in use. |
| A rejected pack could change a later upgrade. | Bad names and conflicting steps fail before placement. The tests compare the project, lock and migration results. |
| A key move required a project file that already used the new key. | Preview and apply both accept the old key. A rename within a table preserves comments and order. |
| An upgrade could damage a multiline list or hide earlier pack changes. | Repeating the upgrade keeps both tool probes. The runner still offers changed defaults from an earlier pack. |

The runner prepares four local files in memory. An I/O error during the writes can still leave a partial upgrade.
The preview covers key moves in the project file. It does not simulate every file rename in the project.

## Short checks

From `runner/`, use the following command after a change to these checks.
For a single defect, keep only the applicable test name. The complete verification tiers still apply before delivery.

```sh
cargo test --locked --offline --lib --test no_vcs --test pack_typescript_inputs -- \
  upgrade::tests::preflight upgrade::tests::placement unit_steps test_output \
  compiler_steps commands::verify::unchecked
```

All 26 tests passed. The three test programs took a total of 17 seconds, excluding compilation and lock waits.

A separate Node.js trial used two packages without Git. Both ran `node --test | cat`.
Their tests read the same file under `shared/**`. The project listed that pattern in `[scope] build_inputs`.

| Change | Result | Seconds |
| --- | --- | ---: |
| Start with both tests correct | Both passed | 3.74 |
| Change only the shared value | Both failed despite exit code zero | 3.77 |
| Restore the value and remove one test script | `UNKNOWN` identified that unit | 1.27 |
| Restore the script | The affected unit passed. The other skipped. | 1.76 |

## Installation trials

Use the [end-to-end cases](../../../runner/tests/packs_e2e.rs) only when installation or tool behavior changes.
These cases install tools in disposable projects. Each case must pass with healthy code and identify a planted fault.
The total includes setup and the fault checks. Compilation of the test program is separate.

| Project | First healthy result in seconds | Total seconds |
| --- | ---: | ---: |
| JavaScript | At most 73.07 | 73.07 |
| TypeScript | At most 120.30 | 120.30 |
| Python with dependencies | At most 133.54 | 133.54 |
| Python without setup | At most 47.28 | 47.28 |
| Go | At most 116.38 | 116.38 |
| Rust at the root, repeat | 247.22 | 262.62 |
| Rust in a folder, repeat | 236.71 | 271.63 |

The first run used up to three concurrent projects. Both default Rust runs exceeded the local 600 s experiment limit during installation.
The other five projects passed. The totals give upper bounds on their first healthy results.

The Rust repeats ran one at a time with the same pins and checks.
The experiment used a local Cargo registry cache and these process settings.

```sh
CARGO_PROFILE_RELEASE_OPT_LEVEL=0 CARGO_PROFILE_RELEASE_LTO=false CARGO_BUILD_JOBS=6 \
  cargo test --locked --offline --test packs_e2e -- --ignored --test-threads=1 rust
```

The outer Cargo command runs offline. The installation commands inside the tests can use the network.
The observer checked for the first successful report every 0.15 s.
The machine load, cache, concurrency and build settings varied. The experiment cannot isolate the effect of one setting.
The default Rust installation still needs evidence for the five-minute goal.

## Agent instructions

Two fresh agents each fixed a shared endpoint error in the same small Python project without Git.
Both had the same tools, authority, local skills and tests. Only the map and its managed source differed.
The short version had ten instruction lines plus the headings and template markers.

| Map | Words | Approximate seconds reported by the agent | Calls reported by the agent | Owner questions |
| --- | ---: | ---: | ---: | ---: |
| Short | 151 | 50 | 8 | 0 |
| Installed | 543 | 45 | 6 | 0 |

Both agents added a test. Each test failed on the original code and passed after the repair.
Each solution passed six independent cases twice without changing its inputs.
The cases covered empty input, negative values, chains, nested and duplicate spans, gaps and single points.
Both agents reported the skipped history checks and the deferred CI check.
One task gives no basis to select a map. Keep the existing map for the next comparison.

A fresh core install has 38,865 words in 54 Markdown files.
The standards contain 29,400 words. One section of `quality-measures.md` accounts for 5,654 words.
The size probe counts headings and examples. These counts do not measure how much an agent reads.

## Next experiments in order

1. Repeat the two Rust installs on the same host. Alternate normal and reduced optimization with fixed concurrency.
   Time tool installation, the first healthy result and the first detected fault separately. Keep the pins and source checks.
2. Shorten one section in a disposable template. Compare rule IDs, measure rows, anchors and links before and after the edit.
   Test a fresh installation and an upgrade with a local edit. Keep the 15,000-word goal open.
3. Compare maps on more fresh tasks. Include abandoned attempts. Use the existing study plan and independent checks.
4. Test delivery in an authorized adopter repository. Check the first CI run, review accuracy and owner contact on real changes.

Keep one [owner decision](../../owner-queue.md) for the protected changes. Require CI and current independent review before merge.
