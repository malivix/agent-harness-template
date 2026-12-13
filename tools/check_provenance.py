"""Find missing provenance rows for a committed Nexo inventory. Requires Python 3.11."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from time import monotonic

if sys.version_info < (3, 11):
    print(
        "unsupported Python version (inventory-python)\nhelp: use Python `3.11` or later",
        file=sys.stderr,
    )
    sys.exit(2)

import tomllib

if __package__:
    from .bounded_output import OutputTooLarge, read_output
else:
    from bounded_output import OutputTooLarge, read_output

INVENTORY_BYTES = 4 * 1024 * 1024
SOURCE_BYTES = 8 * 1024 * 1024
SOURCE_SECONDS = 15
INVENTORY = Path(__file__).resolve().parents[1] / "docs/provenance.toml"
STANDARDS = "docs/standards/"
QUALITY = STANDARDS + "quality-measures.md"
COMMANDS = ("xtask/src/commands.rs", "xtask/src/main.rs")
HOOKS = "xtask/src/hook.rs"
GATES = "harness/gates.toml"


class InventoryError(Exception):
    """The source or the inventory cannot support a comparison."""

    def __init__(self, code, problem, remedy):
        super().__init__(f"{problem} (inventory-{code})\nhelp: {remedy}")


def read_source(repository, revision):
    if not re.fullmatch(r"[a-f0-9]{40}(?:[a-f0-9]{24})?", revision):
        raise InventoryError(
            "commit", "invalid commit ID", "supply the full lowercase commit ID"
        )
    environment = {
        key: value for key, value in os.environ.items() if not key.startswith("GIT_")
    }
    environment["GIT_NO_LAZY_FETCH"] = "1"

    remaining = SOURCE_BYTES
    deadline = monotonic() + SOURCE_SECONDS

    def git(*arguments):
        nonlocal remaining
        command = ["git", "--no-replace-objects", "-C", repository, *arguments]
        data = read_output(command, remaining, deadline - monotonic(), environment)
        remaining -= len(data)
        return data.decode("utf-8")

    if git("rev-parse", "--verify", revision + "^{commit}").strip() != revision:
        raise InventoryError(
            "format", "commit ID mismatch", "check the repository format"
        )
    records = git("ls-tree", "--full-tree", "-rz", revision)
    paths = set()
    contents = {}
    for entry in records.rstrip("\0").split("\0"):
        metadata, path = entry.split("\t", 1)
        paths.add(path)
        if path in (*COMMANDS, HOOKS, GATES) or re.fullmatch(
            r"docs/standards/[^/]+\.md", path
        ):
            mode, kind, identifier = metadata.split()
            if mode not in ("100644", "100755") or kind != "blob":
                raise InventoryError(
                    "mode", "expected a regular file", "check the source layout"
                )
            contents[path] = git("cat-file", "blob", identifier)
    return paths, contents


def find_names(paths, folder):
    return {
        path.removeprefix(folder).split("/", 1)[0].removesuffix(".md")
        for path in paths
        if path.startswith(folder)
    }


def require_rows(rows, group):
    if not isinstance(rows, list) or not all(isinstance(row, dict) for row in rows):
        raise InventoryError(
            "rows",
            f"invalid rows in `{group}`",
            "check the TOML array of tables",
        )
    return rows


def observed_names(paths, contents):
    # Keep the extraction rules in step with runner/tests/provenance.rs.
    standards = [text for path, text in contents.items() if path.startswith(STANDARDS)]
    gates = tomllib.loads(contents[GATES])
    observed = {
        "file": paths,
        "rule": {
            name
            for text in standards
            for name in re.findall(r"^#{2,4} ([A-Z]+-\d+[a-z]?)\b", text, re.MULTILINE)
        },
        "measure": set(re.findall(r"QM-\d+[a-z]?(?:\.[a-z0-9-]+)?", contents[QUALITY])),
        "step": {
            step["id"]
            for tier in ("fast", "full", "scheduled")
            for step in require_rows(gates.get(tier, []), tier)
        },
        "skill": find_names(paths, ".agents/skills/"),
        "agent": find_names(paths, ".agents/agents/"),
        "command": {
            name
            for path in COMMANDS
            for name in re.findall(r'name == "([a-z][a-z-]*)"', contents[path])
        },
        "hook": {
            match[1]
            for line in contents[HOOKS].splitlines()
            if (match := re.match(r'^\s*"([a-z][a-z-]*)" =>', line))
        },
    }

    for kind, names in observed.items():
        if not names or any(
            not isinstance(name, str) or not name.strip() for name in names
        ):
            raise InventoryError(
                "source",
                f"missing or invalid `{kind}` names",
                "check the source layout",
            )
    return observed


def read_inventory(data):
    inventory = tomllib.loads(data.decode("utf-8"))
    actions = {
        "keep",
        "generalize",
        "pack",
        "generated",
        "seed",
        "skeleton",
        "example",
        "proposed",
        "retired",
        "drop",
    }
    for kind in ("file", "rule", "measure", "item"):
        seen = set()
        for row in require_rows(inventory[kind], kind):
            if row.get("action") not in actions:
                raise InventoryError(
                    "action",
                    f"invalid `{kind}` action",
                    "check for missing, unknown or open actions",
                )
            name = row["path" if kind == "file" else "id"]
            key = (row["kind"] if kind == "item" else kind, name)
            if (
                any(not isinstance(value, str) or not value.strip() for value in key)
                or key in seen
            ):
                raise InventoryError(
                    "name",
                    f"invalid or duplicate `{kind}` name",
                    "check for duplicate or empty names",
                )
            seen.add(key)
    return inventory


def recorded_names(inventory, kind):
    if kind == "file":
        return {row["path"] for row in inventory["file"]}
    if kind in ("rule", "measure"):
        return {row["id"] for row in inventory[kind]}
    kinds = {"step", "check"} if kind == "step" else {kind}
    names = {row["id"] for row in inventory["item"] if row["kind"] in kinds}
    if kind in ("command", "hook"):
        return {name.split()[0] for name in names}
    return names


def compare(options):
    try:
        source = observed_names(*read_source(options.repository, options.revision))
        if not options.inventory.is_file():
            raise InventoryError(
                "path", "expected an inventory file", "check the path to the inventory"
            )
        with options.inventory.open("rb") as stream:
            data = stream.read(INVENTORY_BYTES + 1)
        if len(data) > INVENTORY_BYTES:
            raise InventoryError(
                "size",
                f"the inventory exceeds `{INVENTORY_BYTES}` bytes",
                "check the full file separately",
            )
        inventory = read_inventory(data)
        gaps = {
            kind: names - recorded_names(inventory, kind)
            for kind, names in source.items()
        }
        return source, hashlib.sha256(data).hexdigest(), gaps
    except OutputTooLarge:
        raise InventoryError(
            "output",
            f"the Git output exceeds `{SOURCE_BYTES}` bytes",
            "check the complete source separately",
        ) from None
    except subprocess.TimeoutExpired:
        raise InventoryError(
            "timeout",
            f"the Git read exceeded `{SOURCE_SECONDS}` seconds",
            "check the local clone",
        ) from None
    except subprocess.SubprocessError:
        raise InventoryError(
            "git",
            "cannot read the source commit",
            "check the local repository and commit ID",
        ) from None
    except RecursionError:
        raise InventoryError(
            "nesting",
            "excessive TOML nesting",
            "check the inventory and gate definitions",
        ) from None
    except (OSError, ValueError, LookupError, TypeError, AttributeError):
        raise InventoryError(
            "input",
            "cannot read the inventory or source",
            "check the files and their format",
        ) from None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", type=Path)
    parser.add_argument("revision", help="Full Nexo commit ID")
    parser.add_argument(
        "--names", action="store_true", help="List missing names for local review"
    )
    parser.add_argument(
        "--inventory",
        type=Path,
        default=INVENTORY,
        help="Compare a local copy of the complete inventory",
    )
    options = parser.parse_args()
    try:
        source, digest, gaps = compare(options)
    except InventoryError as error:
        parser.error(str(error))
    print("Source", options.revision)
    print("Inventory SHA-256", digest)
    count = 0
    for kind, names in source.items():
        missing = gaps[kind]
        print(f"{kind} {len(names)} observed, {len(missing)} missing")
        if options.names:
            for name in sorted(missing):
                print(f"  {kind} {json.dumps(name)}")
        count += len(missing)
    if count:
        print("Review the missing rows. Use --names to list them locally.")
        return 1
    print("All observed names have rows. Check actions and behavior separately.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
