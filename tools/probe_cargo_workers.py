"""Compare independent Cargo checks in a disposable, offline workspace."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
from time import monotonic

if __package__:
    from .bounded_output import run_bounded
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from bounded_output import run_bounded


MODES = ("serial", "alternate", "grouped")
BUILD = """fn main() {
    println!("cargo:rerun-if-changed=width");
    let width = std::fs::read_to_string("width").unwrap();
    println!("cargo:rustc-env=WIDTH={width}");
}
"""
SUPPORT = """#[cfg(feature = "active")]
pub fn only() {}
#[cfg(feature = "active")]
pub const WIDTH: usize = env!("WIDTH").len();
#[cfg(not(feature = "active"))]
pub const WIDTH: usize = 1;
"""
SOURCE = "const _: [u8; 1] = [0; relay::WIDTH];\n"


def pack(keys, count):
    """Place the largest feature groups first. Split only when no worker fits."""
    groups = {}
    for name, key in keys.items():
        groups.setdefault(key, []).append(name)
    workers = [[] for _ in range(count)]
    capacity = (len(keys) + count - 1) // count
    for group in sorted(groups.values(), key=len, reverse=True):
        while group:
            choices = [worker for worker in workers if len(worker) < capacity]

            def cost(worker):
                gap = capacity - len(worker) - len(group)
                return gap < 0, abs(gap)

            best = min(choices, key=cost)
            cut = capacity - len(best)
            best.extend(group[:cut])
            group = group[cut:]
    return workers


def validate(result, root, name, fault):
    """Require the requested library or the exact planted error and a final verdict."""
    events = [json.loads(line) for line in result.stdout.splitlines()]
    success = fault is None
    if (result.returncode != (0 if success else 101) or not events
            or events[-1]["reason"] != "build-finished" or events[-1]["success"] is not success):
        raise ValueError("unexpected build result")
    artifacts = 0
    errors = []
    for row in events[:-1]:
        reason = row["reason"]
        if reason == "build-finished":
            raise ValueError("unexpected build result")
        if reason == "build-script-executed":
            continue
        target = row["target"]
        selected = (target["name"] == name and target["kind"] == ["lib"]
                    and row["manifest_path"] == str(root / name / "Cargo.toml"))
        if reason == "compiler-artifact":
            library = target["name"]
            if library in ("support", "relay") and row["manifest_path"] != str(root / library / "Cargo.toml"):
                raise ValueError("unexpected dependency manifest")
            artifacts += int(selected)
        elif reason == "compiler-message":
            message = row["message"]
            if message["level"] == "error":
                if not selected or not message["code"]:
                    raise ValueError("unrelated error")
                errors.append(message["code"]["code"])
        else:
            raise ValueError("unexpected Cargo event")
    if artifacts != int(success) or errors != ([] if success else [fault]):
        raise ValueError("missing target or mismatched diagnostics")

    return events


def check_outputs(events, folder, features):
    """Check Cargo's reported output paths and feature sets for this worker."""
    folder = folder.resolve()
    scripts = []
    support_id = None
    libraries = []
    for row in events:
        if row["reason"] == "build-script-executed":
            scripts.append(row["package_id"])
            paths = [row["out_dir"]]
        elif row["reason"] == "compiler-artifact":
            paths = row["filenames"]
            name = row["target"]["name"]
            if name in ("support", "relay"):
                if row["target"]["kind"] != ["lib"] or row["features"] != list(features):
                    raise ValueError("unexpected dependency features")
                libraries.append(name)
                if name == "support":
                    support_id = row["package_id"]
        else:
            continue
        if not paths or any(folder not in Path(path).resolve().parents for path in paths):
            raise ValueError("unexpected worker output")
    if not support_id or scripts != [support_id]:
        raise ValueError("unexpected build script")
    if sorted(libraries) != ["relay", "support"]:
        raise ValueError("missing or duplicate dependency")


def fixture(root):
    """Create 24 packages. The relay forwards each feature to the shared library."""
    features = [()] * 14 + [("active",)] * 6 + [("audit",)] * 3 + [("active", "audit")]
    random.Random(37).shuffle(features)
    keys = {f"app{i}": value for i, value in enumerate(features)}

    def library(name, settings, source):
        folder = root / name
        (folder / "src").mkdir(parents=True)
        (folder / "Cargo.toml").write_text(
            f'[package]\nname="{name}"\nversion="0.1.0"\nedition="2021"\n' + settings)
        (folder / "src/lib.rs").write_text(source)

    members = ["support", "relay", *keys]
    (root / "Cargo.toml").write_text('[workspace]\nresolver="2"\nmembers=' + json.dumps(members))
    library("support", "[features]\nactive=[]\naudit=[]\n", SUPPORT)
    (root / "support/build.rs").write_text(BUILD)
    library("relay", '[dependencies]\nsupport={path="../support"}\n'
            '[features]\nactive=["support/active"]\naudit=["support/audit"]\n', "pub use support::*;\n")
    for name, values in keys.items():
        library(name, '[dependencies]\nrelay={path="../relay",features=' + json.dumps(values) + '}', SOURCE)
    return keys


def call(root, env, *args):
    """Use one bounded command. Discard external diagnostics."""
    return run_bounded(args, 1024 * 1024, 30, env, cwd=root)


def disk_kib(output, target):
    """Require one nonnegative du total for the requested directory."""
    line, = output.splitlines()
    amount, path = line.split(maxsplit=1)
    if not amount.isdigit() or path != os.fsencode(target):
        raise ValueError("unexpected disk total")
    return int(amount)


def measure(root, env, keys, workers, target, phase):
    """Run one command per package. Return only complete measurements."""
    broken = phase == "fault"
    direct = next(name for name, flags in keys.items() if not flags)
    (root / "support/width").write_text("12" if broken else "1")
    (root / direct / "src/lib.rs").write_text(SOURCE + ("pub fn bad() { relay::only(); }" if broken else ""))
    expected = {}
    if broken:
        expected = {name: "E0308" for name, flags in keys.items() if "active" in flags}
        expected[direct] = "E0425"

    def run(pair):
        index, names = pair
        folder = target / str(index)
        settings = dict(env, CARGO_TARGET_DIR=str(folder), CARGO_BUILD_BUILD_DIR=str(folder / "build"))
        checked = []
        for name in names:
            result = call(root, settings, "cargo", "check", "--locked", "--offline",
                          "--lib", "--message-format=json", "-p", name)
            events = validate(result, root, name, expected.get(name))
            check_outputs(events, folder, keys[name])
            checked.append(name)
        return checked

    start = monotonic()
    with ThreadPoolExecutor(len(workers)) as pool:
        checked = sum(pool.map(run, enumerate(workers)), [])
    elapsed = round(1000 * (monotonic() - start))
    if sorted(checked) != sorted(keys):
        raise ValueError("incomplete package coverage")
    disk = call(root, env, "du", "-sk", str(target))
    disk.check_returncode()
    return phase, len(checked), len(expected), elapsed, disk_kib(disk.stdout, target)


def trial(root, first):
    env = {key: os.environ[key] for key in ("PATH", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN") if key in os.environ}
    env.update(HOME=str(root), CARGO_HOME=str(root / "home"), TMPDIR=str(root), CARGO_NET_OFFLINE="true")
    keys = fixture(root)
    call(root, env, "cargo", "generate-lockfile", "--offline").check_returncode()
    plans = {"serial": [list(keys)], "alternate": [list(keys)[i::4] for i in range(4)],
             "grouped": pack(keys, 4)}
    table = []
    index = MODES.index(first)
    for mode in MODES[index:] + MODES[:index]:
        with tempfile.TemporaryDirectory(dir=root) as work:
            for phase in ("clean", "fault", "repair"):
                table.append((mode, *measure(root, env, keys, plans[mode], Path(work), phase)))
    return table


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--first", choices=MODES, default=MODES[0])
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory() as work:
            table = trial(Path(work).resolve(), args.first)
    except (OSError, ValueError, KeyError, TypeError, IndexError, subprocess.SubprocessError):
        print("cargo-workers: incomplete trial. Check the toolchain, disk and package results.", file=sys.stderr)
        return 2
    print("mode phase packages detected ms KiB")
    for row in table:
        print(*row)
    return 0


if __name__ == "__main__":
    sys.exit(main())
