"""Install this repository's branch runner on a private Linux worker."""

import os
import signal
import subprocess
import sys
import tempfile
from pathlib import Path


def cancel(signum, _frame):
    raise SystemExit(128 + signum)


def build(root, profile, folders, seconds):
    command = [
        "cargo",
        "install",
        "--locked",
        "--profile",
        profile,
        "--path",
        "runner",
        "--root",
        root,
    ]
    process = subprocess.Popen(
        command,
        env={**os.environ, **folders, "CARGO_INCREMENTAL": "0"},
        start_new_session=True,
    )
    try:
        code = process.wait(timeout=seconds)
    except (subprocess.TimeoutExpired, KeyboardInterrupt, SystemExit) as error:
        # Keep the group leader unreaped until its workers receive the same signal.
        if process.returncode is None:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait(timeout=1)
        if not isinstance(error, subprocess.TimeoutExpired):
            raise
        sys.exit(
            f"Branch install exceeded {seconds:g} s. Check Cargo logs and worker load."
        )
    if code or not os.access(root / "bin/harness", os.X_OK):
        sys.exit(f"Branch install failed (Cargo exit {code}). Check the build log.")


def install(seconds):
    fast = os.environ["GITHUB_JOB"] == "fast"
    root = Path(tempfile.mkdtemp(prefix="branch.", dir=os.environ["RUNNER_TEMP"]))
    folders = dict.fromkeys(
        ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"),
        str(root / "target"),
    )
    build(root, "dev" if fast else "harness-ci", folders, seconds)
    if fast:
        with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as output:
            for name, value in folders.items():
                print(f"{name}={value}", file=output)
    with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as output:
        print(root / "bin", file=output)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, cancel)
    install(float(sys.argv[1]))
