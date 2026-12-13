# Reuse Rust tools in CI

Status: Proposed
Owner: agent
Date: 2026-12-13

Use this option on isolated Linux or macOS workers with Python 3.11 or later.
It restores cargo-deny, cargo-llvm-cov and cargo-nextest. Keep the installer and every check.
Other tools keep their usual installation and schedule.

## Prepare a worker image

1. Use a clean, trusted build of the project. Run `harness tools install` with the approved pins.
2. Run the [helper](../../tools/ci_tools.py) from the pinned template in the project root.
3. Put the three executables in a read-only image folder. Keep the digest in a separate trusted file.
   Use the same compiler and compatible system libraries on the worker.

```sh
python3 -I -B "$template/tools/ci_tools.py" .harness/tools/bin --fingerprint
```

The digest covers the three file hashes, the complete tools file, OS, CPU, compiler report and recipe ID.
The build supplies provenance. The digest only checks identity. Never take the digest from the restore folder or a PR.
Keep PR jobs away from the image builder and its credentials. See [T-01](../../tools/THREATS.md#t-01).

## Use the image

Use a fresh checkout per job with one writer. Check that the runner pin includes the helper and its pipe reader.
With a custom install, use the paths in that pinned clone.

Follow the [two-PR procedure](README.md#5-the-owners-job) for an existing project.

1. Append the command below to the existing `[ci]` setup list in `harness/project.toml`. Review and merge the setting.
2. Start from the updated default branch. Run `harness sync`. Review and merge the generated workflows.
   Check that the restore precedes the installer in each job. The first branch still uses the old setting.

```toml
setup = ['python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_tools.py" /opt/rust-tools --expect "$(cat /etc/rust-tools.sha256)"']
```

| Result | Next step |
| --- | --- |
| Restored | The installer checks hashes and runs the normal version probes. |
| Missing file, linked executable or digest mismatch | The installer uses the usual source route. Check the image before the next run. |
| Bad digest format, linked state or existing tools | Correct the digest or use a clean checkout. |

The helper copies only those three files. It writes new hash records and moves the whole folder into place after verification.
A file above the restore limit gives a miss. The limits are 1 MiB for pins and 128 MiB per tool.
The compiler report has a 16 KiB limit and a 10 second deadline.
It never imports test results, credentials, Cargo metadata or a build directory.

## Trial

In seven fresh local checkouts on macOS, restore and the standard PR install took 0.70 to 0.74 seconds.
The median was 0.72 seconds. Two simultaneous jobs used separate checkouts. Neither invoked Cargo or curl.
The trial used existing binaries with matching pins. It tested reuse, not image provenance or hosted CI time.
A separate trial used substitute installers. A hit needed zero installations. A corrupt file required all three.
When Cargo failed, the installer returned exit code 4. In a temporary project the first PR held the setting.
The second added the restore before all four install steps across both workflows.

Run `python3 -B -m unittest tools.test_ci_tools` to test the helper. The installer trials ran separately.

Keep crate checks separate. In a three-crate trial, one package needed an undeclared dependency feature.
Clippy failed with E0425 on that package alone. A combined run passed because its sibling enabled the feature.
