"""Try the runner's three retained settings files separately before installation."""

import argparse
import os
import re
import stat
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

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


def run(folder, command):
    with (folder / "diagnostic").open("w+b") as output:
        result = subprocess.run(
            [RUNNER, *command], cwd=folder, stdin=subprocess.DEVNULL, check=False,
            stdout=subprocess.DEVNULL, stderr=output, timeout=SECONDS,
            env={"PATH": os.defpath, "HOME": str(folder)},
        )
        output.seek(0)
        return result.returncode, output.read(DIAGNOSTIC_BYTES)


def rejection(name, data):
    """Only init sees the tool settings. No verification loads a project gate."""
    with TemporaryDirectory(dir="/tmp") as work:
        folder = Path(work).resolve()
        target = folder / "harness" / name
        if name == "tools.toml":
            target.parent.mkdir()
        elif run(folder, INIT)[0]:
            raise TrialError("setup", "cannot install the control", "check the runner and template")
        target.write_bytes(data)
        code, error = run(folder, PROBES[name])
        if code == 0:
            return None
        match = re.match(re.escape(os.fsencode(target)) + rb"(:[0-9]+)?: ", error)
        if code != 3 or not match:
            raise TrialError("run", f"cannot confirm `harness/{name}`", "check the runner in a disposable copy")
        return (match[1] or b"").decode("ascii")


def check(name, data):
    line = rejection(name, data)
    if line is None and rejection(name, b"[invalid\n") is None:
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
    project = parser.parse_args().project
    try:
        inputs = snapshot(project)
        if not inputs:
            print("no retained settings in scope")
            return 0
        results = {name: check(name, data) for name, data in inputs.items()}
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
