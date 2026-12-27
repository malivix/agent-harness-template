"""Install this repository's branch runner on a private Linux worker."""

import hashlib
import os
import signal
import subprocess
import sys
import tempfile
from pathlib import Path


def run_cargo(command, environment, seconds):
    # A signal can arrive before Popen returns the process handle. Defer it until
    # the caller owns the group. Leave the leader unreaped until cleanup.
    pending = None
    waiting = False

    def stop(signum, _frame):
        nonlocal pending
        pending = signum
        if waiting:
            raise InterruptedError

    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGALRM):
        signal.signal(sig, stop)
    signal.setitimer(signal.ITIMER_REAL, seconds)
    process = subprocess.Popen(command, env=environment, start_new_session=True)
    try:
        waiting = True
        if pending is None:
            os.waitid(os.P_PID, process.pid, os.WEXITED | os.WNOWAIT)
    except InterruptedError:
        pass
    finally:
        waiting = False
        signal.setitimer(signal.ITIMER_REAL, 0)
    if pending is not None:
        os.killpg(process.pid, signal.SIGKILL)
    code = process.wait(timeout=1)
    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, signal.SIG_DFL)
    if pending == signal.SIGALRM:
        sys.exit(
            f"branch-timeout: install exceeded `{seconds:g}` s\nhelp: check Cargo logs and worker load"
        )
    if pending is not None:
        sys.exit(128 + pending)
    if code:
        sys.exit(f"branch-build: Cargo exited with `{code}`\nhelp: check the build log")


FOLDERS = ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR")


def folder_of_steps(target):
    # In a folder outside of the checkout, the runner gives each checkout a folder of its own
    # (runner/src/verify/build_folder.rs). The steps find only what was built there.
    checkout = Path.cwd().resolve()
    if target.resolve().is_relative_to(checkout):
        return target
    name = hashlib.sha256(os.fsencode(checkout)).hexdigest()[:16]
    return target / f"harness-{name}"


def install(seconds):
    fast = os.environ["GITHUB_JOB"] == "fast"
    # sccache keys include output paths. Never reuse another build's files.
    parent = Path(os.environ["RUNNER_TEMP"])
    root = parent / "branch.build"
    try:
        root.mkdir(mode=0o700)
    except FileExistsError:
        root = Path(tempfile.mkdtemp(prefix="branch.", dir=parent))
    target = root / "target"
    built = str(folder_of_steps(target) if fast else target)
    settings = {**dict.fromkeys(FOLDERS, built), "CARGO_INCREMENTAL": "0"}
    if fast:
        # As in `ci_env` of harness/gates.toml: with another level the steps build all crates again.
        settings["CARGO_PROFILE_DEV_OPT_LEVEL"] = "0"
    profile = "dev" if fast else "harness-ci"
    command = [
        "cargo",
        "install",
        "--locked",
        "--bin",
        "harness",
        "--profile",
        profile,
        "--path",
        "runner",
        "--root",
        root,
    ]
    run_cargo(command, {**os.environ, **settings}, seconds)
    binary = root / "bin/harness"
    if not binary.is_file() or not os.access(binary, os.X_OK):
        sys.exit(
            "branch-binary: no executable at `bin/harness`\nhelp: check the binary name and install permissions"
        )
    if fast:
        with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as output:
            for name in FOLDERS:
                print(f"{name}={target}", file=output)
    with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as output:
        print(binary.parent, file=output)


if __name__ == "__main__":
    try:
        install(float(sys.argv[1]))
    except subprocess.TimeoutExpired:
        sys.exit("branch-cleanup: Cargo did not exit\nhelp: discard this worker")
    except (OSError, KeyError) as error:
        sys.exit(
            f"branch-setup: cannot install the runner (`{error}`)\nhelp: check the job environment and file permissions"
        )
