"""Publish two independent measurements per artifact from trusted clean builds."""

import hashlib
import json
import os
import re
import stat
from dataclasses import dataclass
from pathlib import Path

if __package__:
    from .build_reports import write_report
else:
    from build_reports import write_report


@dataclass(frozen=True)
class Build:
    """One completed build. The service supplies stable identifiers within a pair."""

    revision: str
    item: str
    path: Path
    run: str
    root: str
    user: str
    started_ns: int
    elapsed_ns: int
    compiler: str
    version: str
    settings: list[str]


def require(ok):
    if not ok:
        raise ValueError("unusable repeat build")


def measure(build, index):
    for value in (build.started_ns, build.elapsed_ns):
        require(type(value) is int and 0 < value < 2**64)
    fd = os.open(build.path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
    with os.fdopen(fd, "rb") as stream:
        info = os.fstat(fd)
        require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= 2**32)
        digest = hashlib.sha256()
        remaining = info.st_size
        while remaining:
            block = stream.read(min(remaining, 1024 * 1024))
            require(block)
            digest.update(block)
            remaining -= len(block)
        after = os.fstat(fd)
        require(
            info.st_size == after.st_size
            and info.st_mtime_ns == after.st_mtime_ns
            and info.st_ctime_ns == after.st_ctime_ns
        )
    # Pair-local ordinals reveal only that each condition was distinct.
    return (info.st_dev, info.st_ino), {
        "run": index,
        "root": index,
        "user": index,
        "started_ns": build.started_ns,
        "elapsed_ns": build.elapsed_ns,
        "bytes": info.st_size,
        "sha256": digest.hexdigest(),
    }


def pair(first, second, used):
    for field in ("run", "root", "user"):
        a, b = getattr(first, field), getattr(second, field)
        require(all(isinstance(v, str) and v.strip() for v in (a, b)) and a != b)
    require(first.started_ns != second.started_ns)
    require(
        first.compiler == second.compiler
        and re.fullmatch(r"[a-zA-Z0-9._+-]+", first.compiler)
    )
    require(
        first.version == second.version
        and re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,3}", first.version)
    )
    settings = first.settings
    require(isinstance(settings, list) and settings == second.settings)
    require(all(isinstance(v, str) and v.strip() and v.isprintable() for v in settings))
    aid, a = measure(first, 1)
    bid, b = measure(second, 2)
    require(aid != bid and aid not in used and bid not in used)
    used.update((aid, bid))
    return {
        "revision": first.revision,
        "item": first.item,
        "compiler": first.compiler,
        "version": first.version,
        "settings_sha256": hashlib.sha256(
            json.dumps(settings, separators=(",", ":")).encode()
        ).hexdigest(),
        "copies": [a, b],
    }


def collect(head, bases, build):
    require(
        isinstance(bases, list)
        and 1 <= len(bases) <= 4
        and len(set(bases)) == len(bases)
    )
    require(isinstance(head, str) and len(head) in (40, 64))
    require(
        all(
            isinstance(oid, str)
            and len(oid) == len(head)
            and re.fullmatch("[0-9a-f]+", oid)
            for oid in [head, *bases]
        )
    )
    revisions = {head, *bases}
    groups = {}
    used = set()
    for job in build():
        require(isinstance(job, Build) and job.revision in revisions)
        parts = job.item.split("/")
        require(
            1 < len(parts)
            and len(job.item) <= 512
            and all(
                p not in (".", "..") and re.fullmatch("[a-zA-Z0-9._+-]+", p)
                for p in parts
            )
        )
        group = groups.setdefault((job.revision, job.item), [])
        group.append(job)
        require(len(group) <= 2 and len(groups) <= 8192)
    require(groups and all(len(g) == 2 for g in groups.values()))
    return {
        "format": 1,
        "producer": "repeat-builds/1",
        "complete": True,
        "head": head,
        "bases": sorted(bases),
        "artifacts": [pair(*group, used) for group in groups.values()],
    }


def export(folder, head, bases, build):
    """Call build() under the publication lock and measure its finished packages.

    Return both builds or neither for each item and revision. Keep both files
    available in trusted directories until export returns. Every output
    must have its own file, including across revisions. A missing pair
    leaves the runner's declared item open. No application code runs here.
    """
    write_report(Path(folder), "repeat", lambda: collect(head, bases, build))
