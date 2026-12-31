"""Run a trusted compiler callback once per declared target, revision and option set."""

import fcntl
import hashlib
import json
import os
import re
import stat
import tempfile
import tomllib
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Job:
    """A trusted build service supplies a clean source tree for this revision."""

    revision: str
    manifest: str
    target: str
    options: tuple[str, ...]


@dataclass(frozen=True)
class Result:
    """Use failed for a compiler rejection and error for an incomplete invocation."""

    compiler: str
    version: str
    settings: list[str]
    outcome: str


COMPILERS = {"Cargo.toml": "rustc", "go.mod": "go", "package.json": "tsc"}


def require(ok):
    if not ok:
        raise ValueError("invalid compiler matrix or result")


def component(name, limit=128):
    return (
        isinstance(name, str)
        and 0 < len(name) <= limit
        and not name.startswith("-")
        and name not in (".", "..")
        and re.fullmatch(r"[a-zA-Z0-9._+-]+", name)
    )


def combinations(declaration):
    require(isinstance(declaration, bytes) and len(declaration) <= 8388608)
    rows = tomllib.loads(declaration.decode("utf8")).get("build_target", [])
    require(isinstance(rows, list))
    groups = {}
    for row in rows:
        require(
            isinstance(row, dict)
            and set(row) in ({"manifest", "target"}, {"manifest", "target", "options"})
        )
        path, target, options = row["manifest"], row["target"], row.get("options", [])
        require(
            isinstance(path, str)
            and isinstance(target, str)
            and isinstance(options, list)
            and all(isinstance(s, str) for s in options)
        )
        # A conflicting declaration invalidates this entire target. The runner
        # reports its gap from the same policy even though we send no job.
        key = (path, target)
        valid = (
            key not in groups
            and len(path) <= 512
            and all(component(part, 512) for part in path.split("/"))
            and Path(path).name in COMPILERS
            and component(target)
            and len(options) <= 64
            and all(component(s) for s in options)
            and len(options) == len(set(options))
            and len(f"{path}@{target}[{','.join(options)}]") <= 1024
        )
        groups[key] = options if valid else None
        require(len(groups) <= 8192)
    pairs = set()
    for (path, target), options in groups.items():
        if options is None:
            continue
        pairs.add((path, target, ()))
        pairs.add((path, target, tuple(sorted(options))))
        pairs.update((path, target, (s,)) for s in options)
        require(len(pairs) <= 8192)
    return pairs


def record(job, result):
    require(isinstance(result, Result))
    require(result.compiler == COMPILERS[Path(job.manifest).name])
    require(result.outcome in ("passed", "failed", "unavailable", "error"))
    if result.outcome in ("passed", "failed"):
        require(
            isinstance(result.version, str)
            and re.fullmatch(r"[0-9]+\.[0-9]+(?:\.[0-9]+)?", result.version)
        )
    settings = result.settings
    require(
        isinstance(settings, list)
        and all(isinstance(s, str) and s.strip() and s.isprintable() for s in settings)
    )
    digest = hashlib.sha256(
        json.dumps(settings, separators=(",", ":")).encode()
    ).hexdigest()
    return {
        "revision": job.revision,
        "build": {
            "manifest": job.manifest,
            "target": job.target,
            "options": job.options,
        },
        "compiler": result.compiler,
        "version": result.version if result.outcome in ("passed", "failed") else "",
        "settings_sha256": digest,
        "outcome": result.outcome,
    }


def collect(head, bases, check):
    require(isinstance(bases, dict) and 1 <= len(bases) <= 4)
    require(isinstance(head, str) and len(head) in (40, 64))
    require(
        all(
            isinstance(oid, str)
            and len(oid) == len(head)
            and re.fullmatch("[0-9a-f]+", oid)
            for oid in [head, *bases]
        )
    )
    pairs = set.intersection(*(combinations(data) for data in bases.values()))
    require(pairs)
    rows = []
    for revision in dict.fromkeys([head, *sorted(bases)]):
        for manifest, target, options in sorted(pairs):
            job = Job(revision, manifest, target, options)
            rows.append(record(job, check(job)))
    return {
        "format": 1,
        "producer": "target-builds/1",
        "complete": True,
        "head": head,
        "bases": sorted(bases),
        "checks": rows,
    }


def export(folder, head, bases, check):
    """Write targets.json under the checkout's Git builds directory.

    bases maps full commit IDs to the original harness/declared.toml bytes.
    check(Job) returns a Result from the project's trusted compiler job. It must
    use the exact revision and options and exclude selectors from settings.
    A failed or interrupted export leaves targets.pending until the next success.
    """
    folder = Path(folder)
    require(stat.S_ISDIR(folder.lstat().st_mode))
    fd = os.open(
        folder / "targets.lock",
        os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK,
        0o600,
    )
    with os.fdopen(fd, "wb"):
        require(stat.S_ISREG(os.fstat(fd).st_mode))
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        pending = folder / "targets.pending"
        pending.mkdir(exist_ok=True)
        require(stat.S_ISDIR(pending.lstat().st_mode))
        payload = json.dumps(
            collect(head, bases, check), separators=(",", ":")
        ).encode()
        require(len(payload) <= 8388608)
        with tempfile.TemporaryDirectory(dir=folder) as temp:
            path = Path(temp) / "targets.json"
            path.write_bytes(payload)
            path.replace(folder / "targets.json")
        pending.rmdir()
