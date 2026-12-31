"""Atomic publication of local build reports."""

import fcntl
import json
import os
import stat
import tempfile
from pathlib import Path


def require(ok):
    if not ok:
        raise ValueError("unusable build report destination or payload")


def write_report(folder, name, prepare):
    """Publish a complete trusted build result under a per-report lock."""
    require(name in ("scripts", "targets", "repeat"))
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
