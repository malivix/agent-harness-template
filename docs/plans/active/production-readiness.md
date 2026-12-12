# Production readiness

**Status on 2026-12-12** · Keep use experimental. The local results support further trials.
We lack evidence for deployment on critical projects.

## What counts as ready?

Keep the [six agreed goals and decision rules](../../research/measurement/2026-12-10-good-version-plan.md).
Record the tested revision, environment, case count and missing evidence for each decision.
A skipped, deferred or unmeasured check cannot establish a pass.

| Goal | Evidence so far | What is missing |
| --- | --- | --- |
| Installation | [Fast setup](../done/2026-12-12-short-setup.md) used local caches and detected planted faults. | Repeat clean Rust, TypeScript and Python installations. Include the first passing check in the five minutes. |
| CI | [Local setup and upgrade trials](../done/2026-12-12-pack-integration.md) cover generated files. | Observe the first pull request of a new adopter on GitHub. Verify the required job and independent enforcement of protected changes. |
| Autonomy | [Four local retries](../done/2026-12-12-fast-cycle.md) needed no owner question. | Observe ten merged pull requests in one real project. Count needless questions and approvals for ordinary work. |
| Reports | The same trials exposed two empty log citations. Both repeat reports cited the gate. | Compare each claim in the ten pull requests with the actual check records. Include omitted checks. |
| Review | The agreed test needs 16 known defects and eight clean changes. | Run the independent comparison. Require at least 13 detections and at most one false alarm. |
| Size and value | A fresh core install at `f3fd6ac` has 38,744 words in 54 Markdown files. | Reach 15,000 words and run the agreed comparison with a ten-line agent map. Keep rule meaning and local links intact. |

Check the current forge settings before a real trial. [R-88](../../rulings.md) records an earlier gap in workflow review.
A local check cannot establish what the forge enforces.
Keep the [owner queue](../../owner-queue.md) separate from routine experiments.

## Local engineering trials

**Proposed.** Test the following additional risks before using the harness with a large team.
The results below use disposable projects and debug builds on one macOS host.
Each trial checks an observable outcome. Elapsed times depend on host load.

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

### Snapshot identity and memory

On Unix, a literal backslash can occur inside a file name.
The original snapshot combined two distinct paths. A new failing input then gave SKIP and exit code 0.
The [CLI cases](../../../runner/tests/no_vcs.rs) now require FAIL for the new path, a literal name and an ambiguous old snapshot.
An additional case verifies selection after a file removal during migration (R-123).

The [memory probe](../../../tools/probe_snapshot.py) compares a control with a 32 MiB input.
It compares digests with Python's SHA-256 implementation at block, padding and read boundaries.
It changes only the final byte of the input and plants a failure outside the snapshot.
The runner must detect the change, run the program and keep the last successful snapshot.

| Runner | Control peak | Peak with large input | Increase |
| --- | ---: | ---: | ---: |
| `8a03dd7` | 10.20 MiB | 74.20 MiB | 64.00 MiB |
| `f3fd6ac` | 10.19 MiB | 10.19 MiB | 0.00 MiB at this precision |

The reader now uses a buffer for 64 KiB of input at a time (R-124).
The file list and digest map still grow with the number of paths.

### Selection in a large project

At `f3fd6ac`, the [selection probe](../../../tools/probe_units.py) used 128 units with 32 files each.
Each program printed its unit path and looked for a fault marker. The probe checked the executed paths and saved results.

| Change | Programs | Outcome | Repeat time |
| --- | ---: | --- | ---: |
| Initial run | 128 | All passed | 2.01 s |
| None | 0 | SKIP | 0.21 s |
| Fault in the last unit | 1 | Correct failure | 0.22 s |
| Shared input with the fault still present | 128 | Correct failure | 1.86 s |

Both failed runs left the successful snapshot intact.
These are shell programs on a local disk. The trial excludes compilation and service startup.

## Repeat the short trials

Use the local dependency cache. Run the commands from the repository root.
The interruption trial requires a POSIX host. The memory probe supports macOS and Linux.

```sh
(cd runner && cargo build --locked --offline --bin harness)
python3 -B tools/probe_contention.py --burst
python3 -B tools/probe_snapshot.py
python3 -B tools/probe_units.py --units 128 --files 32
python3 -B tools/probe_template.py
```

## Next experiments

1. Measure the effect of ledger growth on a single retry. Compare an empty ledger with a long, valid history.
   Keep the same program and evidence. Check for missing records after concurrent appends.
2. Interrupt a verifier during a write. Check which result the next agent sees. Repeat after recovery.
3. Test an offline reference set on installation and upgrade. Compare IDs, decisions, links, edited files and task outcomes.
4. Collect CI and team evidence in an authorized adopter. Record only counts and references that the team permits.
   Keep evaluation inputs separate from development fixtures.
