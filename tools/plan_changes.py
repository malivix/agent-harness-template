"""Reduce complete, trusted Terraform plan JSON to opaque object identities."""

import hashlib
import json
import re
from dataclasses import dataclass

if __package__:
    from .build_reports import require, step_report, write_report
else:
    from build_reports import require, step_report, write_report


@dataclass(frozen=True)
class Approval:
    """An existing decision authenticated and supplied separately by the owner service."""

    revision: str
    step: str
    plan_sha256: str
    item: str
    action: str


@dataclass(frozen=True)
class Plan:
    revision: str
    step: str
    settings: list[str]
    document: bytes
    state_sha256: str
    scope: str
    approvals: tuple[Approval, ...] = ()


def _unique(pairs):
    data = {}
    for name, value in pairs:
        require(name not in data)
        data[name] = value
    return data


def _invalid(_value):
    raise ValueError("invalid plan")


def _document(raw, *, parse_float=float):
    require(isinstance(raw, bytes) and 0 < len(raw) <= 8388608)
    try:
        data = json.loads(
            raw,
            object_pairs_hook=_unique,
            parse_float=parse_float,
            parse_constant=_invalid,
        )
    except (ValueError, RecursionError):
        raise ValueError("invalid plan") from None
    require(isinstance(data, dict) and data.get("format_version") == "1.2")
    require(
        isinstance(data.get("terraform_version"), str)
        and re.fullmatch(r"1\.[0-9]+\.[0-9]+", data["terraform_version"])
    )
    require(data.get("complete") is True and data.get("errored") is False)
    require(data.get("deferred_changes", []) == [])
    return data


def _parse(raw):
    data = _document(raw)
    if "resource_changes" not in data:
        require(
            "prior_state" not in data
            and data.get("applyable") is False
            and data.get("planned_values") == {"root_module": {}}
            and data.get("configuration") == {"root_module": {}}
        )
        data["resource_changes"] = []
    changes = data.get("resource_changes")
    require(isinstance(changes, list) and len(changes) <= 8192)
    return data


def _part(text):
    return (
        isinstance(text, str)
        and len(text) <= 128
        and re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_-]*", text)
    )


def _module(prefix):
    if not isinstance(prefix, str) or len(prefix) > 2048:
        return False
    while prefix:
        match = re.match(r"module\.[A-Za-z_][A-Za-z_0-9-]*", prefix)
        if not match:
            return False
        prefix = prefix[match.end() :]
        if prefix.startswith("["):
            try:
                index, end = json.JSONDecoder().raw_decode(prefix, 1)
            except ValueError:
                return False
            if type(index) not in (int, str) or not prefix[end:].startswith("]"):
                return False
            if type(index) is int and index < 0:
                return False
            prefix = prefix[end + 1 :]
        if prefix:
            if not prefix.startswith(".module."):
                return False
            prefix = prefix[1:]
    return True


def _key(entry):
    require(isinstance(entry, dict))
    provider = entry.get("provider_name")
    require(isinstance(provider, str) and len(provider) <= 384)
    parts = provider.split("/")
    require(
        len(parts) == 3
        and all(_part(s) for s in parts[0].split("."))
        and all(_part(s) for s in parts[1:])
    )
    name = entry.get("name")
    kind = entry.get("type")
    require(_part(name) and _part(kind))
    mode = entry.get("mode")
    require(mode in ("data", "managed"))
    prefix = entry.get("module_address", "")
    require(_module(prefix))
    address = entry.get("address")
    require(isinstance(address, str) and len(address) <= 2048)
    expected = (
        (prefix + "." if prefix else "")
        + ("data." if mode == "data" else "")
        + kind
        + "."
        + name
    )
    if "index" in entry:
        index = entry["index"]
        require(type(index) in (str, int) and (isinstance(index, str) or index >= 0))
        expected += "[" + json.dumps(index, ensure_ascii=False) + "]"
    require(address == expected and not any(ord(c) < 32 for c in address))
    deposed = entry.get("deposed", "")
    require("deposed" not in entry or _part(deposed))
    return provider + "/" + kind, address, deposed


def identity(entry):
    """Match a change to the item printed by the runner, without exposing its address."""
    data = json.dumps(_key(entry), separators=(",", ":")).encode()
    return hashlib.sha256(data).hexdigest()


def _action(entry):
    change = entry.get("change")
    require(isinstance(change, dict))
    actions = change.get("actions")
    if entry["mode"] == "data":
        require(actions in (["read"], ["no-op"]))
        return None
    if actions in (["no-op"], ["create"], ["update"]):
        return None
    if actions == ["delete"]:
        return "delete"
    require(actions in (["delete", "create"], ["create", "delete"]))
    return "replace"


def _original(entry, address):
    """Undo a same-type move in the root module for state comparison only."""
    require(isinstance(address, str) and len(address) <= 2048)
    kind, _, _ = _key(entry)
    require(entry["mode"] == "managed" and not entry.get("module_address"))
    require(address.startswith(entry["type"] + "."))
    name, bracket, suffix = address.split(".", 1)[1].partition("[")
    original = dict(entry, address=address, name=name)
    original.pop("index", None)
    if bracket:
        require(suffix.endswith("]"))
        original["index"] = json.loads(suffix[:-1])
    require(_key(original)[0] == kind)
    return original


def _starting_state(prior, moves):
    if prior is None:
        require(not moves)
        return None
    root = prior["values"].get("root_module", {})
    require(isinstance(root, dict))
    if "resources" not in root:
        require(not moves)
        return prior
    resources = root["resources"]
    require(isinstance(resources, list))
    by_address = {}
    seen = set()
    for entry in resources:
        kind, address, _ = _key(entry)
        require(address not in seen)
        seen.add(address)
        if address in moves:
            previous, expected = moves.pop(address)
            require(kind == expected)
            entry = _original(entry, previous)
        key = entry["address"]
        require(key not in by_address)
        by_address[key] = entry
    require(not moves)
    root["resources"] = [by_address[key] for key in sorted(by_address)]
    return prior


def observe(plan):
    require(plan.scope == "full")
    doc = _parse(plan.document)
    data = doc["resource_changes"]
    prior = doc.get("prior_state")
    if "prior_state" in doc:
        require(isinstance(prior, dict) and isinstance(prior.get("values"), dict))
        require(
            isinstance(plan.state_sha256, str)
            and re.fullmatch("[a-f0-9]{64}", plan.state_sha256)
        )
    else:
        require(plan.state_sha256 == "empty")
    moves = {}
    approvals = set(plan.approvals)
    digest = hashlib.sha256(plan.document).hexdigest()
    changes = []
    seen = set()
    for entry in data:
        kind, address, deposed = _key(entry)
        require((address, deposed) not in seen)
        seen.add((address, deposed))
        if "previous_address" in entry:
            require(address not in moves and not deposed)
            _original(entry, entry["previous_address"])
            moves[address] = (entry["previous_address"], kind)
        action = _action(entry)
        if prior is None and entry["mode"] == "managed":
            require(entry["change"]["actions"] == ["create"])
        if action is None:
            continue
        item = identity(entry)
        if Approval(plan.revision, plan.step, digest, item, action) in approvals:
            action = "approved-" + action
        changes.append(f"{action}:{kind}:{item}")
    before = [
        doc["terraform_version"],
        plan.state_sha256,
        _starting_state(prior, moves),
    ]
    context = hashlib.sha256(
        json.dumps(before, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()
    return {"kind": "plan", "context_sha256": context, "changes": sorted(changes)}


def export(folder, head, bases, plans):
    """Load saved plans under the report lock. Never run Terraform here."""
    write_report(
        folder,
        "plans",
        lambda: step_report(head, bases, plans, "plan-changes/1", observe),
    )
