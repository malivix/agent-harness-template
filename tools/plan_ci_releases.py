"""Write a local Git patch for publisher releases. Run from the adopter root."""

import argparse
import difflib
import os
import re
import subprocess
import sys
from pathlib import Path

import tomllib

TEMPLATE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TEMPLATE / "tools"))
from bounded_output import read_output
from ci_releases import catalog, matches
from ci_tools import MAX_PINS, chunks

SETUP = 'python3 -I -B "$RUNNER_TEMP/harness-runner/tools/ci_releases.py" --download'


def tool_changes(text, rows, arch):
    if not isinstance(rows, dict):
        raise TypeError
    newline = "\r\n" if "\r\n" in text else "\n"
    count = 0
    for name, release in catalog().items():
        row = rows.get(name)
        if not isinstance(row, dict):
            continue
        digest = release[arch]["binary"]
        candidate = {"sha256": digest, **row}
        if not matches(name, candidate, release, arch):
            print(f"{name} keeps its current installation")
            continue
        count += 1
        if "sha256" not in row:
            header = f"[tool.{name}]"
            text = text.replace(header, f'{header}{newline}sha256 = "{digest}"', 1)
            rows[name] = candidate
    if not count:
        sys.exit(
            "release-plan: no matching tools\nhelp: compare source, version and CPU with the catalog"
        )
    return text


def project_changes(text, config):
    runner = config["harness"]
    ci = config["ci"]
    if not all(isinstance(table, dict) for table in (runner, ci, config["project"])):
        raise ValueError
    prefix, revision = (
        read_output(
            [
                "git",
                "-C",
                str(TEMPLATE),
                "rev-parse",
                "--show-prefix",
                "--verify",
                "HEAD",
            ],
            128,
            10,
            {"PATH": os.environ["PATH"]},
        )
        .decode()
        .splitlines()
    )
    if (
        prefix
        or runner.get("runner_rev") != revision
        or not isinstance(runner.get("template_repo"), str)
        or not runner["template_repo"].strip()
        or config["project"].get("runner") != "harness"
        or runner.get("crate_dir") != ""
        or ci.get("install_harness")
    ):
        sys.exit(
            "release-runner: expected this pinned template and its installed runner\nhelp: review the runner revision and install settings"
        )
    setup = ci["setup"]
    if not isinstance(setup, list) or not all(isinstance(s, str) for s in setup):
        raise ValueError
    prepared = setup[:1] == [SETUP]
    other = setup[1:] if prepared else setup
    if any("ci_tools.py" in step or "ci_releases.py" in step for step in other):
        sys.exit(
            "release-setup: another restore command is present\nhelp: select one tool setup method"
        )
    if prepared:
        return text
    entry = f"'{SETUP}'" + (", " if setup else "")
    setup.insert(0, SETUP)
    return re.sub(
        r"(?m)^[ \t]*setup[ \t]*=[ \t]*\[", lambda m: m[0] + entry, text, count=1
    )


def changes(name, transform):
    path = f"harness/{name}.toml"
    original = b"".join(chunks(Path(path), MAX_PINS)).decode()
    expected = tomllib.loads(original)
    updated = transform(original, expected)
    if len(updated.encode()) > MAX_PINS or tomllib.loads(updated) != expected:
        raise ValueError
    if updated == original:
        return ""
    if not original.endswith("\n"):
        raise ValueError
    return "".join(
        difflib.unified_diff(
            original.splitlines(True),
            updated.splitlines(True),
            "a/" + path,
            "b/" + path,
        )
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arch", choices=["aarch64", "x86_64"])
    parser.add_argument("patch", type=Path)
    args = parser.parse_args()
    try:
        if Path("harness").is_symlink() or os.path.lexists(args.patch):
            raise ValueError
        project = changes("project", project_changes)
        pins = changes("tools", lambda s, cfg: tool_changes(s, cfg["tool"], args.arch))
        if not project and not pins:
            print("release setup already present")
            return
        with open(
            args.patch, "xb", opener=lambda path, flags: os.open(path, flags, 0o600)
        ) as f:
            f.write((project + pins).encode())
        print("review the local patch before applying it")
    except (
        OSError,
        KeyError,
        TypeError,
        ValueError,
        RecursionError,
        subprocess.SubprocessError,
    ):
        sys.exit(
            "release-plan: cannot prepare patch\nhelp: check the template checkout, TOML files and unused output path"
        )


if __name__ == "__main__":
    main()
