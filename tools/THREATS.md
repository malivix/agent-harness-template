# CI tools and checkout reports

Status: Proposed
Owner: agent
Date: 2026-12-15

## T-01

| Field | Value |
| --- | --- |
| Paths | [ci_tools.py](ci_tools.py) and [bounded_output.py](bounded_output.py) |
| Asset | The executable that the installer probes and the gate runs. |
| Attacker | A cache writer who can replace a program and its hash record. |
| STRIDE | Tampering |
| Mitigation | Check the staged copies against a separate trusted digest. Ignore supplied records. Use a fresh private checkout and a trusted compiler. The reader still limits compiler stdout by time and bytes. |
| Builder | Only trusted builds may write the store. A hard-linked file can affect several images. Check existing objects and links before reuse. Publish a complete folder in one rename. Keep the worker mount read-only and verify each private copy. |
| Test | [Concurrent builds, damaged files and sidecars](test_ci_tools.py), [Go metadata, changed compiler and missing binary](test_go_tools.py) |
| Last review | 2026-12-15 |

The [worker setup](../docs/guide/ci-tools.md) assumes isolated workers.
The helper cannot protect a compromised builder, compiler, host or workflow.
For Go, only the trusted builder reads embedded metadata. A worker checks the complete image digest before it installs any copy.
Go build metadata can identify a stale tool. It cannot prove who built the file.

## T-02

| Field | Value |
| --- | --- |
| Paths | [Linux release setup](ci_releases.py), [planner](plan_ci_releases.py), [catalog](ci_releases.toml), copy and pipe helpers in T-01, [probe](probe_linux_install.sh) and [workflow](../.github/workflows/linux-install.yml) |
| Asset | Tool bytes passed to the normal installer |
| Attacker | A cache writer can replace an archive and its checksum. A project can change pins. |
| STRIDE | Tampering |
| Mitigation | Read URLs and both hashes from the trusted template. Require the same executable hash in the project row. Hash the archive before parsing it. Copy one regular member to a fixed name. Check the executable and the staged copy. Downloads keep the stdout limit and deadline. The new diagnostic mode stays off. |
| Test | [Release tests](test_ci_releases.py) cover forged records, links, timeout and pin changes. [Plan tests](test_plan_ci_releases.py) check the revision, patch, setup order and duplicate rejection. |
| Last review | 2026-12-15 |

With `--go-tools`, apply T-01 and T-02 to the same project pin bytes.
Use separate private staging for the Go group until the digest matches.
On a miss, keep every partial copy outside the folder that receives releases.
[Combined restore tests](test_ci_releases.py) check both failures and a retry.

Run the planner from a clean, reviewed template clone. It checks the Git revision only.
It reads local settings and writes a new private patch. Keep the patch local. Its context can contain project data.
The planner keeps one exact download command in place. It rejects duplicate or competing restore commands.
Review preceding steps that provide Python or curl. The planner does not verify those programs.

Trust the reviewed template clone, publisher build, system tools and worker. Use an isolated checkout with one writer.
The trial runs PR code and tools on a disposable worker with read access to repository contents and no saved checkout credentials.
A PR can change the catalog, probe and workflow together. A pass cannot prove release provenance.
T-05 also uses this download function for a pinned runner. The helper never runs a downloaded program. The normal installer runs the version probe.
Use a read-only mount for `--archives`. A miss can still incur the full source install cost.
For `--download`, trust the worker to isolate the cache folder and its parents from project writes.
Treat each file as untrusted. Read bounded regular files by archive digest. Replace a verified file atomically.
An advisory lock on a directory per digest coordinates fills. Never accept a file on the strength of the lock.
Open the lock directory without following links. Recheck the archive and executable after waiting.
The [tests](test_ci_releases.py) cover concurrent fills, corrupt and oversized files, changed pins and failed writes.

## T-05

| Field | Value |
| --- | --- |
| Paths | [Installed runner](ci_runner.py), [generated install](../runner/src/sync/ci.rs), [source build](../runner/ci-install.sh), [settings](../runner/src/config/project/extra.rs), release helper and workflow in T-02 |
| Asset | The executable that grades the project |
| Attacker | A cache writer who replaces the runner and its sidecar. An earlier job can leave a folder or link at the install path. |
| STRIDE | Tampering |
| Mitigation | Quote clone arguments. Reject options, workflow expressions and YAML line breaks. Check the clone commit. Hash a private copy with the revision, OS and CPU. Compare with the reviewed digest before installation. Create the private install folder exclusively. On collision, create a random one. Give the pinned script private build folders. Update the job path only on success. |
| Test | [Archive and fallback](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md#can-ci-restore-a-compressed-runner), [runner tests](test_ci_runner.py), [folder collisions](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md#can-separate-jobs-use-the-same-build-path), [job isolation](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md#can-jobs-share-a-cargo-folder) and [install trial](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md#can-ci-reuse-an-installed-runner) |
| Last review | 2026-12-15 |

**Worker check (R-269).** Read up to 1 MiB from a regular project file.
Reject remote archives before any request. Use a disposable folder and the normal hash checks.
Never run a candidate. Output fixed reasons without paths, file contents or digest values.
See `WorkerImage` in the [runner tests](test_ci_runner.py).
The result applies only to the pins and bytes checked at that time. Keep verification in the job.


An archive writer can supply oversized, incomplete or substituted data.
Use a fixed GitHub release location only on explicit selection. Send no credentials.
Apply the T-02 download limits. Verify the archive hash before expanding one bounded gzip member.
Keep the executable fingerprint independent of the archive. A `release:` request sends the version and platform. A `github:` request sends the archive hash.

Keep the [worker directory](../docs/guide/ci-tools.md#run-two-runner-revisions-on-one-worker) read-only for jobs.
Only the trusted builder stages files. Link a complete archive into place. Never replace a different file.
Use the exact reviewed hash for lookup. A missing entry cannot select a neighboring build.

Trust the builder, reviewed workflow, pinned clone and isolated worker.
For R-257, mount a trusted bare mirror read-only. Check the exact commit ID and ignore Git replacement objects.
Restore only the tools in a fresh private directory with a separate index.
The [mirror test](../runner/src/sync/ci.rs) checks a later revision, an absent mirror and an invalid mode.
Protect the temporary parent folder throughout the job. A concurrent writer can replace a new folder.
A source build trusts any compiler cache the worker configures.
The digest cannot prove which source produced the binary.
The file signature check only screens out text and empty files. Use local storage. A blocked filesystem can stall a read.

Without a fingerprint, older commits without the script can still use shared Cargo folders. Isolate those jobs.

## T-06

| Field | Value |
| --- | --- |
| Paths | [Gate reader](report_gate.py) |
| Asset | The saved result and private comparison details |
| Attacker | A changed gate record can contain false counts or private text. |
| STRIDE | Tampering and information disclosure |
| Mitigation | Check counts and totals. Require a positive finding count for a partial list on PASS or REPORT. Return the line index for inspection. Keep private text out of the summary. |
| Test | [Partial lists, malformed counts and copied records](test_report_gate.py) |
| Last review | 2026-12-14 |

## T-08

| Field | Value |
| --- | --- |
| Paths | [Git link probe](probe_git_links.py) and [bounded output](bounded_output.py) |
| Asset | Evidence for private targets and the confidentiality of the link list |
| Failure | A mutable checkout, partial object store or misleading fragment can produce a false match. |
| Mitigation | Use trusted Git and a trusted clone at its root. Disable replacements, lazy fetch and transport. Send only object IDs to the batch reader. Check each response and recompute each blob ID. Print counts, row numbers and fixed reasons. |
| Test | [Git fixtures](test_probe_git_links.py) cover replacement, missing history and blobs, malformed records and unavailable anchors. |
| Last review | 2026-12-15 |

Trust the operator's repository mapping, Git metadata, tools and filesystem.
Run on a private worker. Keep the dump, clone and temporary files off shared storage.
The result describes selected URLs in the supplied dump. It cannot certify completeness, remote access or a rendered page.

**Replay (R-279).** The same set of links can arrive in a different order.
Hash the original dump bytes, including line endings.
Hash the repository and pin together in a second digest. Recompute the complete report before printing any replayed row.
Reject changed, truncated and oversized reports. Keep both files private.
The hashes identify inputs. They provide no authentication or proof of dump completeness.
