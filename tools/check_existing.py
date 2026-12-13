"""Try the runner's three retained settings files separately before installation."""

import argparse
import os
import re
import selectors
import stat
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic

ROOT = Path(__file__).resolve().parents[1]
RUNNER = ROOT / "runner/target/debug/harness"
INIT = ("init", "--from", ROOT, "--packs", "core", "--vcs", "none", "--layout", "folder",
        "--name", "sample", "--owner", "example", "--yes")
PROBES = {
    "gates.toml": ("check", "agents-md"),
    "quality.toml": ("verify", "fast", "--step", "agents-md"),
    "tools.toml": INIT,
}
FILE_BYTES = 1024 * 1024
SECONDS = 10
DIAGNOSTIC_BYTES = 4096


class TrialError(ValueError):
    """Keep local settings and parser messages out of reports."""

    def __init__(self, code, problem, remedy):
        super().__init__(f"{problem} (settings-{code})\nhelp: {remedy}")


def run(runner, folder, command):
    """Stop the runner if its diagnostic exceeds the buffer or the deadline."""
    args = [runner, *command]
    deadline = monotonic() + SECONDS
    error = bytearray()
    with selectors.DefaultSelector() as selector, subprocess.Popen(
        args, cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE, env={"PATH": os.defpath, "HOME": str(folder)},
    ) as process:
        try:
            selector.register(process.stderr, selectors.EVENT_READ)
            while True:
                left = deadline - monotonic()
                if left <= 0 or not selector.select(left):
                    raise subprocess.TimeoutExpired(args, SECONDS)
                part = os.read(process.stderr.fileno(), DIAGNOSTIC_BYTES + 1 - len(error))
                if not part:
                    break
                error.extend(part)
                if len(error) > DIAGNOSTIC_BYTES:
                    raise TrialError("diagnostic", "runner diagnostic too long",
                                     "inspect the settings in a private disposable copy")
            return process.wait(timeout=deadline - monotonic()), error
        finally:
            if process.poll() is None:
                process.kill()


def rejection(runner, name, data):
    """Return None on acceptance, or a location suffix (empty if no line is available).

    Only init sees tool settings. No verification loads a project gate.
    """
    with TemporaryDirectory(dir="/tmp") as work:
        folder = Path(work).resolve()
        target = folder / "harness" / name
        if name == "tools.toml":
            target.parent.mkdir()
        elif run(runner, folder, INIT)[0]:
            raise TrialError("setup", "cannot install the control", "check the runner and template")
        target.write_bytes(data)
        code, error = run(runner, folder, PROBES[name])
        if code == 0:
            return None
        match = re.match(re.escape(os.fsencode(target)) + rb"(:[0-9]+)?: ", error)
        if code != 3 or not match:
            raise TrialError("run", f"cannot confirm `harness/{name}`", "check the runner in a disposable copy")
        return (match[1] or b"").decode("ascii")


def check(runner, name, data):
    line = rejection(runner, name, data)
    if line is None and rejection(runner, name, b"[invalid\n") is None:
        raise TrialError("control", f"runner accepted a broken `{name}`", "check the runner build and command")
    return line


def report(results):
    failed = False
    for name, line in results.items():
        if line is None:
            print(f"parsed harness/{name}")
        else:
            failed = True
            print(f"runner rejected `harness/{name}{line}` (settings-format)")
            print("help: compare the file with the runner requirements before installation")
    return int(failed)


def read_file(directory, name):
    """Read only ordinary files inside the selected settings folder."""
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    try:
        fd = os.open(name, flags, dir_fd=directory)
    except FileNotFoundError:
        return None
    with os.fdopen(fd, "rb") as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise TrialError("input", f"unexpected type for `{name}`", "use a regular file")
        data = stream.read(FILE_BYTES + 1)
    if len(data) > FILE_BYTES:
        raise TrialError("size", f"`{name}` exceeds `{FILE_BYTES}` bytes", "review the complete file separately")
    return data


def snapshot(project):
    if not project.is_dir():
        raise TrialError("root", "missing project folder", "use the path to the project root")
    try:
        try:
            directory = os.open(project / "harness", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        except FileNotFoundError:
            return {}
        try:
            return {name: data for name in PROBES if (data := read_file(directory, name)) is not None}
        finally:
            os.close(directory)
    except OSError:
        raise TrialError("input", "cannot read the settings", "check access and use regular files without links") from None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--runner", type=Path, default=RUNNER, help="absolute path to the trusted runner")
    args = parser.parse_args()
    project = args.project
    try:
        if not args.runner.is_absolute():
            raise TrialError("runner", "relative runner path", "use the absolute path to the trusted runner")
        inputs = snapshot(project)
        if not inputs:
            print("no retained settings in scope")
            return 0
        results = {name: check(args.runner, name, data) for name, data in inputs.items()}
        if snapshot(project) != inputs:
            raise TrialError("changed", "settings changed during the trial", "repeat with a stable copy")
    except TrialError as error:
        print(error)
        return 2
    except (OSError, subprocess.SubprocessError):
        print("cannot complete the trial (settings-runner)\nhelp: build the runner and check temporary storage")
        return 2
    return report(results)


if __name__ == "__main__":
    raise SystemExit(main())
