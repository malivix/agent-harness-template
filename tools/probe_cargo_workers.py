"""Compare independent Cargo checks in a disposable, offline workspace."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import random
import re
from statistics import median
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
PAIR = ("serial", "batched")
STEPS = {"check": ["--message-format=json", "--keep-going"], "test": ["--no-fail-fast"]}
TESTED = SOURCE + "#[test]\nfn width() { assert_eq!(relay::WIDTH, 1); }\n"
PLANTS = {"check": ("pub fn bad() { missing(); }\n", "E0425"), "test": ("#[test]\nfn planted() { panic!(); }\n", "test")}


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


def cargo_args(step, names):
    """Build one Cargo call. Name each package with its own -p."""
    return ["cargo", step, "--locked", "--offline", "--lib", *STEPS[step],
            *(part for name in names for part in ("-p", name))]


def blamed(step, result, root):
    """Return the errors per package, the packages built again and the shared feature sets."""
    faults, built, features = {}, set(), set()
    if step == "test":
        text = result.stderr.decode()
        for name in re.findall(r"`-p (\S+) --lib`", text):
            faults[name] = ["test"]
        return faults, set(re.findall(r"^\s*Compiling (\S+) v", text, re.M)), features
    for line in result.stdout.splitlines():
        row = json.loads(line)
        if row["reason"] not in ("compiler-artifact", "compiler-message"):
            continue
        name = row["target"]["name"]
        library = row["target"]["kind"] == ["lib"]
        if library and row["manifest_path"] != str(root / name / "Cargo.toml"):
            raise ValueError("unexpected manifest")
        if not library:
            continue
        if row["reason"] == "compiler-artifact":
            if not row["fresh"]:
                built.add(name)
            if name == "support":
                features.add(tuple(row["features"]))
        elif row["message"]["level"] == "error" and row["message"]["code"]:
            faults.setdefault(name, []).append(row["message"]["code"]["code"])
    return faults, built, features


def cell(root, env, step, names, batched):
    """Time the Cargo calls only. Record what Cargo reported. A timeout is a failed cell."""
    groups = [names] if batched else [[name] for name in names]
    faults, built, features, failed, spent = {}, set(), set(), 0, 0
    for group in groups:
        start = monotonic()
        try:
            result = run_bounded(cargo_args(step, group), 1024 * 1024, 30, env, cwd=root, diagnostic=step == "test")
        except subprocess.TimeoutExpired:
            return {"calls": len(groups), "timeout": True, "ms": None, "faults": {}}
        spent += monotonic() - start
        found, again, sets = blamed(step, result, root)
        if bool(found) != bool(result.returncode) or not set(found) <= set(group):
            raise ValueError("exit status and blamed packages disagree")
        faults.update(found)
        built |= again
        features |= sets
        failed += bool(result.returncode)
    return {"calls": len(groups), "ms": round(1000 * spent), "failed": failed, "faults": faults,
            "built": sorted(built), "features": sorted(features)}


def compare(root, reps, count):
    """Compare one call per package with one call for all packages. Keep one target folder per mode."""
    env, keys = prepare(root)
    names = list(keys)[:count]
    edited, broken = names[0], names[-1]
    direct = next(name for name in names if not keys[name])
    (root / "support/width").write_text("1")

    def write(name, more=""):
        (root / name / "src/lib.rs").write_text(TESTED + more)

    for name in keys:
        write(name)
    with tempfile.TemporaryDirectory(dir=root) as work:
        cell(root, dict(env, CARGO_TARGET_DIR=work), "check", names, False)
    rows = []
    for rep in range(reps):
        for step in STEPS:
            plant, code = PLANTS[step]
            scenes = [("cold", None, "", {}), ("warm", None, "", {}), ("edit", edited, "pub fn extra() {}\n", {}),
                      ("fault", broken, plant, {broken: [code]})]
            if step == "check":
                scenes.append(("unify", direct, "pub fn gated() { relay::only(); }\n", {direct: ["E0425"]}))
            for mode in PAIR[::-1 if rep % 2 else 1]:
                with tempfile.TemporaryDirectory(dir=root) as work:
                    settings = dict(env, CARGO_TARGET_DIR=work, CARGO_BUILD_BUILD_DIR=str(Path(work) / "build"))
                    for scenario, name, more, planted in scenes:
                        if scenario == "unify":
                            write(broken)
                        if name:
                            write(name, more)
                        rows.append({"rep": rep, "step": step, "scenario": scenario, "mode": mode, "planted": planted,
                                     **cell(root, settings, step, names, mode == "batched")})
                for name in {edited, broken, direct}:
                    write(name)
    return rows


def summarize(rows):
    """Give the median and range per cell. Pair the modes by repetition for the saving."""
    cells = {}
    for row in rows:
        cells.setdefault((row["step"], row["scenario"], row["mode"]), {})[row["rep"]] = row
    table = []
    for (step, scenario, mode), group in cells.items():
        times = [row["ms"] for row in group.values() if row["ms"] is not None]
        base = cells.get((step, scenario, "serial"), {})
        pairs = [100 * (base[rep]["ms"] - row["ms"]) / base[rep]["ms"] for rep, row in group.items()
                 if mode == "batched" and row["ms"] is not None and base.get(rep, {}).get("ms")]
        table.append({"step": step, "scenario": scenario, "mode": mode, "n": len(times),
                      "median_ms": round(median(times)) if times else None,
                      "min_ms": min(times, default=None), "max_ms": max(times, default=None),
                      "right": sum(row["faults"] == row["planted"] for row in group.values()),
                      "saving_pct": round(median(pairs)) if pairs else None})
    return table


def prepare(root):
    env = {key: os.environ[key] for key in ("PATH", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN") if key in os.environ}
    env.update(HOME=str(root), CARGO_HOME=str(root / "home"), TMPDIR=str(root), CARGO_NET_OFFLINE="true")
    keys = fixture(root)
    call(root, env, "cargo", "generate-lockfile", "--offline").check_returncode()
    return env, keys


def trial(root, first):
    env, keys = prepare(root)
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
    parser.add_argument("--batched", type=int, metavar="REPS", help="compare one call per package with one call")
    parser.add_argument("--packages", type=int, default=24, choices=range(2, 25), metavar="2..24")
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory() as work:
            if args.batched:
                table = compare(Path(work).resolve(), args.batched, args.packages)
            else:
                table = trial(Path(work).resolve(), args.first)
    except (OSError, ValueError, KeyError, TypeError, IndexError, StopIteration, subprocess.SubprocessError):
        print("cargo-workers: incomplete trial. Check the toolchain, disk and package results.", file=sys.stderr)
        return 2
    if args.batched:
        for row in table + summarize(table):
            print(json.dumps(row))
        return 0
    print("mode phase packages detected ms KiB")
    for row in table:
        print(*row)
    return 0


if __name__ == "__main__":
    sys.exit(main())
