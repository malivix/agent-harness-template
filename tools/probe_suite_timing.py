"""Measure two runner suites in disposable Git checkouts on Linux or macOS."""

import hashlib
import json
import os
import platform
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from enum import StrEnum
from pathlib import Path
from time import monotonic

if __package__:
    from .bounded_output import run_bounded
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from bounded_output import run_bounded


ROOT = Path(__file__).resolve().parents[1]
SUITES = {"lib": ["--lib"], "ci_base": ["--test", "ci_base"]}
LIMIT_BYTES = 2 * 1024 * 1024
GIT_TIMEOUT_SECONDS = 30
CARGO_TIMEOUT_SECONDS = 120


class Schedule(StrEnum):
    SERIAL = "serial"
    SPLIT = "split"


def describe_failure(error):
    """Report a few failed test names without dumping the process log."""
    if isinstance(error, subprocess.CalledProcessError) and error.stdout:
        names = re.findall(
            rb"^test ([a-zA-Z0-9_:]+) \.\.\. FAILED$", error.stdout, re.MULTILINE
        )
        if names:
            return f"exit `{error.returncode}` with failed tests " + ", ".join(
                f"`{name.decode()}`" for name in names[:4]
            )
    return str(error)


def read_lines(result):
    result.check_returncode()
    return [line for line in result.stdout.decode().splitlines() if line]


def read_inventory(result):
    rows = read_lines(result)
    count = len(rows) - 1
    if count < 1 or rows[-1] != f"{count} tests, 0 benchmarks":
        raise ValueError("invalid test list total")
    names = {row[:-6] for row in rows[:-1] if re.fullmatch(r"\S+: test", row)}
    if len(names) != count:
        raise ValueError("invalid or duplicate test name")
    return names


def verify(result, expected):
    rows = read_lines(result)
    count = len(expected)
    if not count or len(rows) != count + 2 or rows[0] != f"running {count} tests":
        raise ValueError("incomplete test run")
    if set(rows[1:-1]) != {f"test {name} ... ok" for name in expected}:
        raise ValueError("test results differ from the inventory")
    if not re.fullmatch(
        rf"test result: ok\. {count} passed; 0 failed; 0 ignored; 0 measured; "
        r"0 filtered out; finished in [0-9]+(?:\.[0-9]+)?s",
        rows[-1],
    ):
        raise ValueError("invalid test summary")


def require_overlap_seconds(intervals):
    if len(intervals) == 2:
        duration = min(end for _, end in intervals) - max(
            start for start, _ in intervals
        )
        if duration > 0:
            return duration
    raise ValueError("two overlapping commands required")


def make_environment():
    """Only the disposable checkout should control Git and its child commands."""
    environment = {
        key: value for key, value in os.environ.items() if not key.startswith("GIT_")
    }
    return dict(
        environment,
        GIT_CONFIG_NOSYSTEM="1",
        GIT_CONFIG_GLOBAL=os.devnull,
        GIT_NO_REPLACE_OBJECTS="1",
        GIT_TERMINAL_PROMPT="0",
    )


def run_git(folder, *arguments):
    result = run_bounded(
        ["git", *arguments],
        LIMIT_BYTES,
        GIT_TIMEOUT_SECONDS,
        make_environment(),
        cwd=folder,
    )
    result.check_returncode()
    return result.stdout.decode().strip()


def make_checkout(parent, name, revision):
    folder = parent / name
    run_git(
        ROOT,
        "clone",
        "--quiet",
        "--no-checkout",
        "--no-hardlinks",
        "--no-tags",
        str(ROOT),
        str(folder),
    )
    run_git(folder, "checkout", "--quiet", "--detach", revision)
    if run_git(folder, "rev-parse", "HEAD") != revision:
        raise ValueError("checkout differs from the requested revision")
    return folder / "runner"


def run_cargo(folder, suite, *extra):
    target = str(folder / "target")
    environment = dict(
        make_environment(),
        CARGO_NET_OFFLINE="true",
        CARGO_TARGET_DIR=target,
        CARGO_BUILD_TARGET_DIR=target,
        CARGO_BUILD_BUILD_DIR=target,
    )
    command = ["cargo", "test", "--offline", "--locked", *SUITES[suite], "--", *extra]
    return run_bounded(
        command, LIMIT_BYTES, CARGO_TIMEOUT_SECONDS, environment, cwd=folder
    )


def measure(folders, mode):
    mode = Schedule(mode)

    def run(suite):
        start = monotonic()
        result = run_cargo(folders[suite], suite)
        end = monotonic()
        result.check_returncode()
        return result, (start, end)

    start = monotonic()
    with ThreadPoolExecutor(max_workers=2 if mode is Schedule.SPLIT else 1) as pool:
        samples = dict(zip(SUITES, pool.map(run, SUITES), strict=True))
    duration = monotonic() - start
    intervals = [interval for _, interval in samples.values()]
    overlap = require_overlap_seconds(intervals) if mode is Schedule.SPLIT else 0
    return samples, {
        "seconds": round(duration, 3),
        "suite_seconds": {
            suite: round(end - start, 3) for suite, (_, (start, end)) in samples.items()
        },
        "overlap_seconds": round(overlap, 3),
    }


def compare(folder, revision):
    started = monotonic()
    single = make_checkout(folder, "serial", revision)
    serial = dict.fromkeys(SUITES, single)
    serial_setup = monotonic() - started
    started = monotonic()
    split = {suite: make_checkout(folder, suite, revision) for suite in SUITES}
    split_setup = monotonic() - started
    report = {
        "checkout_seconds": {
            "serial": round(serial_setup, 3),
            "split": round(split_setup, 3),
        }
    }
    expected = {}
    # Reverse the warm order to expose drift in machine load.
    schedules = {
        "cold": (Schedule.SERIAL, Schedule.SPLIT),
        "warm": (Schedule.SPLIT, Schedule.SERIAL, Schedule.SERIAL, Schedule.SPLIT),
    }
    for phase, order in schedules.items():
        for mode in order:
            folders = split if mode is Schedule.SPLIT else serial
            name = f"{phase}_{mode}"
            print(f"running {name}", file=sys.stderr, flush=True)
            samples, times = measure(folders, mode)
            for suite, (result, _) in samples.items():
                if phase == "cold":
                    found = read_inventory(run_cargo(folders[suite], suite, "--list"))
                    if expected.setdefault(suite, found) != found:
                        raise ValueError(f"{suite} inventories differ across checkouts")
                verify(result, expected[suite])
            report.setdefault(name, []).append(times)
    report["suites"] = {
        suite: {
            "passed": len(names),
            "sha256": hashlib.sha256("\n".join(sorted(names)).encode()).hexdigest(),
        }
        for suite, names in expected.items()
    }
    return report


def main():
    revision = run_git(ROOT, "rev-parse", "HEAD")
    with tempfile.TemporaryDirectory(prefix="suite-trial-") as folder:
        report = compare(Path(folder), revision)
    print(
        json.dumps(
            {"revision": revision, "machine": platform.machine(), **report},
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(
            f"suite trial failed: {describe_failure(error)}\nhelp: check the listed tests and run each suite separately"
        )
