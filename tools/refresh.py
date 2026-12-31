"""Reduce a trusted, complete read-only refresh and separate inventory comparison."""

import hashlib
import json
from dataclasses import asdict, dataclass
from datetime import UTC, datetime
from decimal import Decimal, InvalidOperation

if __package__:
    from . import plan_changes as plans
    from .build_reports import require, step_report, write_report
else:
    import plan_changes as plans
    from build_reports import require, step_report, write_report


@dataclass(frozen=True)
class Ticket:
    """The owner service authenticates a current ticket for this exact observation."""

    revision: str
    step: str
    source: str
    change: str


@dataclass(frozen=True)
class Inventory:
    """An authenticated listing comparison from the same observation."""

    revision: str
    step: str
    settings: tuple[str, ...]
    refresh_sha256: str
    observed: int
    until: int
    complete: bool
    extras: tuple[dict, ...]


@dataclass(frozen=True)
class Sample:
    revision: str
    step: str
    settings: list[str]
    document: bytes
    scope: str
    until: int
    unmanaged: Inventory | None
    tickets: tuple[Ticket, ...] = ()


def _encode(value):
    return json.dumps(
        value, sort_keys=True, separators=(",", ":"), allow_nan=False
    ).encode()


def source_digest(sample):
    """Match the report bytes, service settings, validity window and inventory."""
    return hashlib.sha256(
        _encode(
            [
                hashlib.sha256(sample.document).hexdigest(),
                sample.settings,
                sample.scope,
                sample.until,
                asdict(sample.unmanaged)
                if isinstance(sample.unmanaged, Inventory)
                else None,
            ]
        )
    ).hexdigest()


def _same(a, b):
    if type(a) in (int, Decimal) and type(b) in (int, Decimal):
        return a == b
    if type(a) is not type(b):
        return False
    if isinstance(a, list):
        return len(a) == len(b) and all(_same(x, y) for x, y in zip(a, b, strict=True))
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(_same(a[key], b[key]) for key in a)
    return a == b


def _difference(entry):
    change = entry.get("change")
    require(isinstance(change, dict) and change.get("after_unknown", {}) == {})
    before = change.get("before")
    require(isinstance(before, dict) and "after" in change)
    after = change["after"]
    if change.get("actions") == ["delete"]:
        require(after is None)
        return "removed", ""
    require(change.get("actions") == ["update"] and isinstance(after, dict))
    fields = [
        key
        for key in before.keys() | after.keys()
        if key not in before or key not in after or not _same(before[key], after[key])
    ]
    require(0 < len(fields) <= 8192 and all(plans._part(field) for field in fields))
    return "changed", ":" + ",".join(
        sorted(hashlib.sha256(key.encode()).hexdigest() for key in fields)
    )


def _refresh(sample):
    require(sample.scope == "full-refresh")
    try:
        doc = plans._document(sample.document, parse_float=Decimal)
    except InvalidOperation:
        raise ValueError("invalid number") from None
    require(doc.get("resource_changes", []) == [])
    for field in ("configuration", "planned_values"):
        require(
            isinstance(doc.get(field), dict)
            and isinstance(doc[field].get("root_module"), dict)
        )
    stamp = doc.get("timestamp")
    require(isinstance(stamp, str))
    instant = datetime.strptime(stamp, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=UTC)
    observed = int(instant.timestamp())
    require(type(sample.until) is int and 0 < observed < sample.until <= 253402300799)
    drift = doc.get("resource_drift", [])
    require(isinstance(drift, list) and (drift or doc.get("applyable") is False))
    return doc["terraform_version"], observed, drift


def observe(sample):
    version, observed, drift = _refresh(sample)
    inventory = sample.unmanaged
    listed = (
        isinstance(inventory, Inventory)
        and inventory.complete is True
        and inventory.revision == sample.revision
        and inventory.step == sample.step
        and inventory.settings == tuple(sample.settings)
        and inventory.refresh_sha256 == hashlib.sha256(sample.document).hexdigest()
        and inventory.observed == observed
        and inventory.until == sample.until
        and isinstance(inventory.extras, tuple)
    )
    extras = inventory.extras if listed else ()
    require(len(extras) + len(drift) <= 8192)
    digest = source_digest(sample)
    tickets = set(sample.tickets)
    keys = set()
    changes = []
    for managed, entries in ((True, drift), (False, extras)):
        for entry in entries:
            kind, address, deposed = plans._key(entry)
            require(entry["mode"] == "managed" and not deposed and address not in keys)
            keys.add(address)
            if managed:
                action, suffix = _difference(entry)
            else:
                require("change" not in entry)
                action, suffix = "unmanaged", ""
            change = f"{action}:{kind}:{plans.identity(entry)}{suffix}"
            if Ticket(sample.revision, sample.step, digest, change) in tickets:
                change = "ticketed-" + change
            changes.append(change)
    return {
        "kind": "drift",
        "context_sha256": hashlib.sha256(version.encode()).hexdigest(),
        "observed": observed,
        "until": sample.until,
        "listed": listed,
        "changes": sorted(changes),
    }


def export(folder, head, bases, samples):
    """Write only sanitized observations. No project or provider code runs here."""
    write_report(
        folder, "drift", lambda: step_report(head, bases, samples, "refresh/1", observe)
    )
