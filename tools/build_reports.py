"""Atomic publication of local build reports."""

import fcntl
import hashlib
import json
import os
import re
import stat
import tempfile
from pathlib import Path


def require(ok):
    if not ok:
        raise ValueError("unusable build report destination or payload")


def check_revisions(head, bases):
    """Check all full commit IDs before asking the build service for work."""
    require(1 <= len(bases) <= 4)
    require(isinstance(head, str) and len(head) in (40, 64))
    require(
        all(
            isinstance(oid, str)
            and len(oid) == len(head)
            and re.fullmatch("[0-9a-f]+", oid)
            for oid in [head, *bases]
        )
    )
    require(len(set(bases)) == len(bases))


def write_report(folder, name, prepare):
    """Publish a complete trusted build result under a per-report lock."""
    require(
        name in ("scripts", "targets", "repeat", "inputs", "setup", "plans", "drift", "provenance")
    )
    require(stat.S_ISDIR(folder.lstat().st_mode))
    fd = os.open(
        folder / f"{name}.lock",
        os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK,
        0o600,
    )
    with os.fdopen(fd, "wb"):
        require(stat.S_ISREG(os.fstat(fd).st_mode))
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        pending = folder / f"{name}.pending"
        # Readers must ignore a previous result even if the build IDs match.
        pending.mkdir(exist_ok=True)
        require(stat.S_ISDIR(pending.lstat().st_mode))
        publish(folder, name, prepare)
        pending.rmdir()


def publish(folder, name, prepare):
    payload = json.dumps(prepare(), separators=(",", ":")).encode()
    require(len(payload) <= 8388608)
    require(stat.S_ISDIR(folder.lstat().st_mode))
    target = folder / f"{name}.json"
    with tempfile.NamedTemporaryFile(dir=folder, delete=False) as stream:
        temp = Path(stream.name)
        try:
            stream.write(payload)
            stream.flush()
            os.fsync(stream.fileno())
            stream.close()
            temp.replace(target)
        finally:
            temp.unlink(missing_ok=True)


def _part(text):
    return text not in (".", "..") and re.fullmatch(
        r"[a-zA-Z0-9._+][a-zA-Z0-9._+-]*", text
    )


def _paths(files):
    require(isinstance(files, (list, tuple)))
    for path in files:
        require(
            isinstance(path, str)
            and len(path) <= 512
            and all(_part(p) for p in path.split("/"))
        )
    require(len(set(files)) <= 8192)
    return sorted(set(files))


def step_report(head, bases, build, producer, unpack):
    check_revisions(head, bases)
    bases = sorted(bases)
    ids = set()
    checks = []
    for item in build():
        require(item.revision in [head, *bases])
        key = (item.step, item.revision)
        require(key not in ids and len(ids) < 40960)
        ids.add(key)
        require(len(item.step) <= 128 and _part(item.step))
        require(
            isinstance(item.settings, list)
            and item.settings
            and all(isinstance(s, str) and s.strip() for s in item.settings)
        )
        settings = json.dumps(item.settings, separators=(",", ":")).encode()
        row = {
            "step": item.step,
            "revision": item.revision,
            "observation": unpack(item),
        }
        row["settings_sha256"] = hashlib.sha256(settings).hexdigest()
        checks.append(row)
    require(checks)
    return {
        "format": 1,
        "producer": producer,
        "complete": True,
        "head": head,
        "bases": bases,
        "checks": checks,
    }
