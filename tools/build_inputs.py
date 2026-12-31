"""Publish project reads or controlled omissions from an isolated builder."""

import hashlib
import json
import re
from dataclasses import asdict, dataclass

if __package__:
    from .build_reports import check_revisions, require, write_report
else:
    from build_reports import check_revisions, require, write_report


class Missing(Exception):
    """The compiler unambiguously named the missing project input."""


@dataclass(frozen=True)
class Step:
    revision: str
    step: str
    settings: list[str]
    observation: dict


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


def reads(project_inputs):
    """Only for exhaustive project reads after classifying generated and toolchain files."""
    return {"kind": "reads", "used": _paths(project_inputs)}


def _attempt(build, path):
    try:
        data = build(path)
    except Missing as error:
        require(path is not None and error.args == (path,))
        return None
    require(isinstance(data, bytes) and data)
    return hashlib.sha256(data).digest()


def _repeat(build, path):
    first = _attempt(build, path)
    require(_attempt(build, path) == first)
    return first


def omissions(candidates, build):
    """Each call builds a fresh copy without one candidate, returning normalized output bytes."""
    paths = _paths(candidates)
    require(paths)
    baseline = _repeat(build, None)
    used, unchanged = [], []
    for path in paths:
        (unchanged if baseline == _repeat(build, path) else used).append(path)
    return {"kind": "omission", "used": used, "unchanged": unchanged}


def _validate(obs):
    require(isinstance(obs, dict))
    used = obs.get("used")
    require(_paths(used) == used)
    if obs.get("kind") == "reads":
        require(set(obs) == {"kind", "used"})
        return
    require(obs.get("kind") == "omission" and set(obs) == {"kind", "used", "unchanged"})
    unchanged = obs["unchanged"]
    require(_paths(unchanged) == unchanged and not set(used).intersection(unchanged))
    require(1 <= len(used) + len(unchanged) <= 8192)


def _report(head, bases, build):
    check_revisions(head, bases)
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
        _validate(item.observation)
        row = asdict(item)
        settings = json.dumps(row.pop("settings"), separators=(",", ":")).encode()
        row["settings_sha256"] = hashlib.sha256(settings).hexdigest()
        checks.append(row)
    require(checks)
    return {
        "format": 1,
        "producer": "build-inputs/1",
        "complete": True,
        "head": head,
        "bases": sorted(bases),
        "checks": checks,
    }


def export(folder, head, bases, build):
    """Start the build under the report lock. Any failure invalidates the last result."""
    write_report(folder, "inputs", lambda: _report(head, bases, build))
