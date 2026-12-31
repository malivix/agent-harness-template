"""Run a trusted setup twice against the same disposable state."""

import hashlib
import re
import subprocess
import tempfile
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

if __package__:
    from .build_reports import _part, _paths, require, step_report, write_report
else:
    from build_reports import _part, _paths, require, step_report, write_report


@dataclass(frozen=True)
class Snapshot:
    """Complete regular-file inventory after one successful pass and its restart events."""

    files: dict[str, str]
    restarts: list[str]


@dataclass(frozen=True)
class Job:
    revision: str
    step: str
    settings: list[str]
    image_sha256: str
    run: Callable[[], Snapshot]


def file(data, mode):
    """Describe contents and executable bits without keeping a copy of the file."""
    require(isinstance(data, bytes) and type(mode) is int)
    return hashlib.sha256(data).hexdigest() + format(mode & 0o111, "03o")


def _pass(run):
    result = run()
    require(isinstance(result, Snapshot) and isinstance(result.files, dict))
    for name in _paths(list(result.files)):
        require(
            all(name[:i] not in result.files for i, c in enumerate(name) if c == "/")
        )
    require(
        all(
            isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}[01]{3}", value)
            for value in result.files.values()
        )
    )
    events = result.restarts
    require(
        isinstance(events, list)
        and len(events) <= 8192
        and all(isinstance(e, str) and len(e) <= 128 and _part(e) for e in events)
    )
    require(len(set(events)) == len(events))
    return dict(result.files), list(events)


def _changes(before, after):
    names = sorted(set(before) | set(after))
    require(len(names) <= 8192)
    with tempfile.TemporaryDirectory() as work:
        for folder, files in [("base", before), ("state", after)]:
            root = Path(work) / folder
            root.mkdir()
            for index, name in enumerate(names):
                if name in files:
                    (root / str(index)).write_text(files[name], encoding="ascii")
        result = subprocess.run(
            [
                "git",
                "diff",
                "--no-index",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--name-status",
                "--",
                "base",
                "state",
            ],
            cwd=work,
            check=False,
            capture_output=True,
            stdin=subprocess.DEVNULL,
            timeout=60,
        )
    require(result.returncode in (0, 1) and not result.stderr)
    changes = []
    for line in result.stdout.decode("ascii").splitlines():
        status, path = line.split("\t")
        folder, number = path.split("/")
        require(
            status in ("A", "M", "D")
            and folder == ("state" if status == "A" else "base")
        )
        require(number.isdecimal() and int(number) < len(names))
        changes.append(
            {"A": "added", "D": "removed", "M": "changed"}[status]
            + ":"
            + names[int(number)]
        )
    require(bool(changes) == bool(result.returncode))
    return changes


def twice(image_sha256, run):
    require(
        isinstance(image_sha256, str) and re.fullmatch("[a-f0-9]{64}", image_sha256)
    )
    before, _ = _pass(run)
    after, restarts = _pass(run)
    changed = _changes(before, after) + ["restart:" + e for e in restarts]
    require(len(changed) <= 8192)
    return {
        "kind": "setup",
        "counts": [len(before), len(after)],
        "changes": sorted(changed),
        "image_sha256": image_sha256,
    }


def export(folder, head, bases, jobs):
    """Each Job supplies the two passes for a fresh instance of its named image."""

    def observe(job):
        expected = job.settings.copy()

        def checked_run():
            result = job.run()
            require(job.settings == expected)
            return result

        return twice(job.image_sha256, checked_run)

    write_report(
        folder, "setup", lambda: step_report(head, bases, jobs, "setup-runs/1", observe)
    )
