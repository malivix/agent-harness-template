"""Measure a core install and check a change in a temporary project. No network."""

import argparse
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from time import monotonic

ROOT = Path(__file__).resolve().parents[1]
ARCHIVE = Path("docs/research/background")


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def check_branch(root, binary, source):
    """A slash in a valid branch name must not make it a file link."""
    subprocess.run(["git", "init", "-q", "-b", "stable/main"], cwd=root,
                   check=True, timeout=10)
    subprocess.run([binary, "init", "--from", source, "--name", "sample",
                    "--owner", "example", "--packs", "core"], cwd=root,
                   check=True, timeout=30, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    require("stable/main" in (root / "AGENTS.md").read_text(),
            "The agent map does not name the branch")
    result = subprocess.run([binary, "check", "links"], cwd=root, text=True,
                            capture_output=True, timeout=30)
    require(result.returncode == 0, result.stdout + result.stderr)
    print("The branch name with a slash passed the links check.")


def probe(root, binary, source, previous):
    def run(*args, expected=0):
        result = subprocess.run(
            [binary, *args], cwd=root, text=True, capture_output=True, timeout=30
        )
        require(result.returncode == expected,
                f"{args} returned {result.returncode}\n{result.stdout}{result.stderr}")
        return result.stdout

    def init(folder):
        run("init", "--from", folder, "--name", "sample", "--owner", "example",
            "--packs", "core", "--layout", "folder", "--vcs", "none")

    if previous:
        old = previous / "template" / ARCHIVE
        require((old / "quality-agent-harness.md").is_file(),
                "Use a template revision that included the original studies.")
        init(previous)
        edited = root / ARCHIVE / "quality-agent-harness.md"
        original = edited.read_bytes() + b"\nLocal note.\n"
        edited.write_bytes(original)
        before = (root / "AGENTS.md").read_text().split("<!-- harness:managed:end -->")[1]
        run("upgrade", "--from", source)
        require(edited.read_bytes() == original, "upgrade lost the local note")
        require(not (root / ARCHIVE / "ci-cache.md").exists(), "old template copy remains")
        require((root / "AGENTS.md").read_text().endswith(before), "project text changed")
        # Exercise the manual repair procedure. Research is outside the normal links check.
        for name in ("quality-complexity.md", "quality-performance.md"):
            target = edited.parent / name
            require(f"]({name})" in edited.read_text(), "Expected a companion link")
            if not target.exists():
                print(f"Upgrade left a missing target. Restoring {name} from the prior version.")
                target.write_bytes((old / name).read_bytes())
            require(target.read_bytes() == (old / name).read_bytes(), "Wrong companion text")
        run("upgrade", "--from", source)
        require(edited.read_bytes() == original, "Repeat upgrade lost the local note")
        for name in ("quality-complexity.md", "quality-performance.md"):
            require((edited.parent / name).is_file(), "Repeat upgrade removed a companion")
    else:
        init(source)

    files = [p for p in root.rglob("*.md") if p.is_file() and not p.is_symlink()]
    print(f"Markdown files {len(files)}, words {sum(len(p.read_text().split()) for p in files)}, "
          f"AGENTS.md words {len((root / 'AGENTS.md').read_text().split())}")
    run("sync", "--check")
    run("verify", "fast")
    docs = root / "docs/runbooks"
    sample = docs / "probe.md"
    sample.write_text("# Probe\n\n[Install](install-harness.md)\n")
    run("verify", "fast", "--step", "links")
    sample.write_text("# Probe\n\n[Install](missing-target.md)\n")
    failure = run("verify", "fast", "--step", "links", expected=1)
    require("missing-target.md" in failure, "failure did not identify the planted link")
    sample.unlink()
    plans = root / "docs/plans"
    active = plans / "active/probe.md"
    active.write_text((plans / "_template.md").read_text())
    run("verify", "fast", "--step", "links")
    active.rename(plans / "done/probe.md")
    run("verify", "fast")
    records = sorted((root / ".artifacts/verify").glob("*/gate.json"))
    rows = json.loads(records[-1].read_text())["lines"]
    for step in ("agents-md", "links", "generated-drift"):
        require(any(row.split()[:2] == ["PASS", step + ":"] for row in rows),
                f"{step} did not pass")
    print("Fast checks passed. The links check accepted the control and found the fault.")
    print(*[row for row in rows if row.startswith(("SKIP", "DEFER", "REPORT"))], sep="\n")
    if previous:
        print("Upgrade kept the edited note and the project text. It removed the unchanged note.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT)
    parser.add_argument("--upgrade-from", type=Path)
    parser.add_argument("--binary", type=Path, default=ROOT / "runner/target/debug/harness")
    args = parser.parse_args()
    require(args.binary.is_file(), "Build the runner first. See README.md.")
    start = monotonic()
    with TemporaryDirectory() as git:
        check_branch(Path(git), args.binary.resolve(), args.source.resolve())
    with TemporaryDirectory() as work:
        prior = args.upgrade_from.resolve() if args.upgrade_from else None
        probe(Path(work), args.binary.resolve(), args.source.resolve(), prior)
    print(f"Elapsed {monotonic() - start:.2f} s")


if __name__ == "__main__":
    main()
