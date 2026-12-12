"""Measure one clean release build and check its behavior on synthetic data."""

import argparse
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic

if __package__:
    from .probe_feedback import fixture
else:
    from probe_feedback import fixture

ROOT = Path(__file__).resolve().parents[1]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check_result(folder, code, output, count, failure):
    gate = json.loads((folder / "gate.json").read_text())
    require(type(gate["code"]) is int and gate["code"] == code, "Unexpected gate result")
    require(gate["tier"] == "fast", "Wrong tier in the gate")
    label = "FAIL" if failure else "PASS"
    rows = [line.split()[0] for line in gate["lines"] if line.split()[1:2] == ["quick:"]]
    require(rows == [label], "Wrong verdict for the test log")
    quality = json.loads((folder / "quality/quick.json").read_text())
    state = "fail" if failure else "ok"
    require(quality["step"] == "quick" and quality["state"] == state
            and type(quality["examined"]) is int and quality["examined"] == count,
            "The quality record lost the test count or verdict")
    require(isinstance(quality["findings"], list), "Expected a list of findings")
    messages = [row["message"] for row in quality["findings"]]
    expected = ["The command exited with zero. The test summary reports " + failure] if failure else []
    require(messages == expected, "The findings differ from the final test summary")
    require((folder / "quick.stdout").read_bytes() == output, "Test output changed or was truncated")


def long_log(binary, work):
    """Change the last summary behind a long path. The command always exits with zero."""
    root = fixture(work / "project")
    log = Path("src", *["project files " + "x" * 52] * 5, "summary.txt")
    (root / log).parent.mkdir(parents=True)
    gates = root / "harness/gates.toml"
    original = 'program = "sh"\nargs = ["-c", "true"]'
    command = 'program = "cat"\nargs = ' + json.dumps([log.as_posix()])
    gates.write_text(gates.read_text().replace(original, command, 1)
                     .replace('parser = "exit-code"', 'parser = "test-output"', 1))
    env = dict(PATH=os.defpath, HOME=str(work), HARNESS_AGENT="1", HARNESS_SESSION="build",
               GIT_CEILING_DIRECTORIES=str(work), GIT_CONFIG_NOSYSTEM="1")
    count = 65536
    prefix = b"ok 1 - application result with spaces\n" * (count - 1)
    archive = root / ".artifacts/verify"
    snapshot = root / ".harness/state/snapshot.json"
    for failed in (0, 1):
        output = prefix + f"# pass {count - failed}\n# fail {failed}\n".encode()
        (root / log).write_bytes(output)
        before = set(archive.glob("*/gate.json"))
        run = subprocess.run([binary, "verify", "fast"], cwd=root, env=env, stdin=subprocess.DEVNULL,
                             capture_output=True, timeout=30)
        added = set(archive.glob("*/gate.json")) - before
        require(run.returncode == failed and len(added) == 1, "Wrong exit or missing gate for test log")
        check_result(added.pop().parent, failed, output, count, "# fail 1" if failed else None)
        if failed:
            require(snapshot.read_bytes() == baseline, "Test failure advanced the snapshot")
        else:
            baseline = snapshot.read_bytes()
    print(f"CLEAR test log, {count} tests, final failure detected", flush=True)


def check_level(log, level):
    """Check Cargo's verbose rustc commands for the runner library and binary."""
    expected = {"harness_runner", "harness"}
    seen = set()
    for line in log.splitlines():
        command = line.strip()
        if not command.startswith("Running `") or "--crate-name " not in command:
            continue
        args = shlex.split(command.removeprefix("Running `").removesuffix("`"))
        if "--crate-name" not in args:
            continue
        name = args[args.index("--crate-name") + 1]
        if name not in expected:
            continue
        seen.add(name)
        # rustc accepts underscores and hyphens in code generation option names.
        flags = [arg for arg in args if "opt-level=" in arg.replace("_", "-")]
        require(not any(arg == "-O" or arg.startswith("@") for arg in args)
                and (flags == [f"opt-level={level}"] or (not flags and level == 0)),
                "Cannot confirm the compiler level. Inspect the Cargo settings and Rust flags.")
    require(seen == expected, "Missing compiler commands. Use the pinned compiler and a clean target.")


def trial(level):
    with TemporaryDirectory(prefix="build-trial-") as temp:
        work = Path(temp).resolve()
        target = work / "target"
        start = monotonic()
        command = ["cargo", "build", "--release", "--locked", "--offline", "--jobs", "5",
                   "--verbose", "--color", "never",
                   "--target-dir", target, "-p", "harness-runner"]
        build = subprocess.run(command, cwd=ROOT / "runner", timeout=180, text=True,
                               env=dict(os.environ, CARGO_PROFILE_RELEASE_OPT_LEVEL=str(level)),
                               stderr=subprocess.PIPE)
        require(build.returncode == 0,
                f"Cargo returned {build.returncode}. In runner, repeat with an empty target directory. "
                f"CARGO_PROFILE_RELEASE_OPT_LEVEL={level} cargo build --release --locked --offline "
                "--jobs 5 --target-dir <empty-dir> -p harness-runner")
        check_level(build.stderr, level)
        built = monotonic()
        binary = target / "release/harness"
        print(f"Level {level}, build {built-start:.2f} s, runner {binary.stat().st_size} bytes", flush=True)
        for name, args in (("units", ["--units", "256", "--files", "32"]),
                           ("snapshot", []), ("recovery", [])):
            begun = monotonic()
            subprocess.run([sys.executable, "-B", ROOT / f"tools/probe_{name}.py",
                            "--binary", binary, *args], check=True, timeout=150)
            print(f"{name} {monotonic()-begun:.2f} s", flush=True)
        begun = monotonic()
        long_log(binary, work)
        end = monotonic()
        print(f"Log {end-begun:.2f} s, all probes {end-built:.2f} s, total {end-start:.2f} s")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--level", required=True, choices=(0, 1, 3), type=int,
                        help="Cargo release optimization level for this build only")
    try:
        trial(parser.parse_args().level)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        sys.exit(f"Trial stopped. {error}")
