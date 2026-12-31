"""Publish project reads or controlled omissions from an isolated builder."""

import hashlib
from copy import deepcopy
from dataclasses import dataclass

if __package__:
    from .build_reports import _paths, require, step_report, write_report
else:
    from build_reports import _paths, require, step_report, write_report


class Missing(Exception):
    """The compiler unambiguously named the missing project input."""


@dataclass(frozen=True)
class Step:
    revision: str
    step: str
    settings: list[str]
    observation: dict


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
    def unpack(item):
        _validate(item.observation)
        return deepcopy(item.observation)

    return step_report(head, bases, build, "build-inputs/1", unpack)


def export(folder, head, bases, build):
    """Start the build under the report lock. Any failure invalidates the last result."""
    write_report(folder, "inputs", lambda: _report(head, bases, build))
