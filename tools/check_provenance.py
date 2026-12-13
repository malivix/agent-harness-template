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
    sys.exit("Use Python 3.11 or later to read TOML files.")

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


class InventoryError(ValueError):
    """The source or the inventory cannot support a comparison."""


def read_source(repository, revision):
    if not re.fullmatch(r"[a-f0-9]{40}(?:[a-f0-9]{24})?", revision):
        raise InventoryError("Check the full lowercase commit ID.")
    environment = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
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
        raise InventoryError("Check the commit ID and the repository format.")
    records = git("ls-tree", "--full-tree", "-rz", revision)
    paths = set()
    contents = {}
    for entry in records.rstrip("\0").split("\0"):
        metadata, path = entry.split("\t", 1)
        paths.add(path)
        if path in (*COMMANDS, HOOKS, GATES) or re.fullmatch(r"docs/standards/[^/]+\.md", path):
            mode, kind, identifier = metadata.split()
            if mode not in ("100644", "100755") or kind != "blob":
                raise InventoryError("Expected a regular file. Check the source layout.")
            contents[path] = git("cat-file", "blob", identifier)
    return paths, contents


def find_names(paths, folder):
    return {
        path.removeprefix(folder).split("/", 1)[0].removesuffix(".md")
        for path in paths if path.startswith(folder)
    }


def observed_names(paths, contents):
    # Keep the extraction rules in step with runner/tests/provenance.rs.
    standards = [text for path, text in contents.items() if path.startswith(STANDARDS)]
    gates = tomllib.loads(contents[GATES])
    observed = {
        "file": paths,
        "rule": {name for text in standards for name in re.findall(r"^#{2,4} ([A-Z]+-\d+[a-z]?)\b", text, re.MULTILINE)},
        "measure": set(re.findall(r"QM-\d+[a-z]?(?:\.[a-z0-9-]+)?", contents[QUALITY])),
        "step": {step["id"] for tier in ("fast", "full", "scheduled") for step in gates.get(tier, [])},
        "skill": find_names(paths, ".agents/skills/"),
        "agent": find_names(paths, ".agents/agents/"),
        "command": {name for path in COMMANDS for name in re.findall(r'name == "([a-z][a-z-]*)"', contents[path])},
        "hook": set(re.findall(r'^\s*"([a-z][a-z-]*)" =>', contents[HOOKS], re.MULTILINE)),
    }

    for kind, names in observed.items():
        if not names or any(not isinstance(name, str) or not name.strip() for name in names):
            raise InventoryError(f"Missing or invalid {kind} names. Check the source layout.")
    return observed


def read_inventory(data):
    inventory = tomllib.loads(data.decode("utf-8"))
    actions = {"keep", "generalize", "pack", "generated", "seed", "skeleton",
               "example", "proposed", "retired", "drop"}
    for kind in ("file", "rule", "measure", "item"):
        seen = set()
        for row in inventory[kind]:
            if row.get("action") not in actions:
                raise InventoryError(f"Check the {kind} actions. Resolve each unknown or open action.")
            name = row["path" if kind == "file" else "id"]
            key = (row["kind"] if kind == "item" else kind, name)
            if any(not isinstance(value, str) or not value.strip() for value in key) or key in seen:
                raise InventoryError(f"Check the {kind} names. Use one nonempty name per row.")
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", type=Path)
    parser.add_argument("revision", help="Full Nexo commit ID")
    parser.add_argument("--names", action="store_true", help="List missing names for local review")
    parser.add_argument("--inventory", type=Path, default=INVENTORY, help="Compare a local copy of the complete inventory")
    options = parser.parse_args()
    try:
        source = observed_names(*read_source(options.repository, options.revision))
        if not options.inventory.is_file():
            raise InventoryError("Check the inventory path. Supply a regular file.")
        with options.inventory.open("rb") as stream:
            data = stream.read(INVENTORY_BYTES + 1)
        if len(data) > INVENTORY_BYTES:
            raise InventoryError(f"The inventory exceeds {INVENTORY_BYTES} bytes. Check the full file separately.")
        inventory = read_inventory(data)
        gaps = {kind: names - recorded_names(inventory, kind) for kind, names in source.items()}
    except OutputTooLarge:
        parser.error(f"Git output exceeds {SOURCE_BYTES} bytes. Check the complete source separately.")
    except subprocess.TimeoutExpired:
        parser.error(f"Git exceeded {SOURCE_SECONDS} seconds. Check the local clone.")
    except InventoryError as error:
        parser.error(str(error))
    except subprocess.SubprocessError:
        parser.error("Git could not read the source. Check the local repository and commit ID.")
    except (OSError, ValueError, LookupError, TypeError, AttributeError):
        parser.error("Cannot read the inventory or source. Check the files and their format.")
    print("Source", options.revision)
    print("Inventory SHA-256", hashlib.sha256(data).hexdigest())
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
