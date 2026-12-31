"""Prepare an offline cargo-deny licence report from a trusted local store.

Requires Python 3.11 or newer. Run this copy from a trusted release separately
from verification. Paths in the local index are relative to its own directory.
"""

import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import tempfile
import tomllib
from pathlib import Path

LIMIT = 8 << 20
VERSIONS = {"cargo-deny 0.21.0", "cargo-deny 0.22.3"}


SOURCES = {
    "cargo": "https://index.crates.io/",
    "npm": "https://registry.npmjs.org/",
    "pypi": "https://pypi.org/simple/",
    "golang": "https://proxy.golang.org/",
}


def require(ok):
    if not ok:
        raise ValueError("incomplete or inconsistent licence data")


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result)
        result[key] = value
    return result


def decode(data):
    return json.loads(data, object_pairs_hook=unique)


def compact(data):
    return json.dumps(data, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def read(root, name):
    relative = Path(name)
    require(not relative.is_absolute() and ".." not in relative.parts)
    path = root
    for part in relative.parts:
        path = path / part
        require(not path.is_symlink())
    info = path.stat()
    require(stat.S_ISREG(info.st_mode) and info.st_size <= LIMIT)
    with path.open("rb") as stream:
        data = stream.read(LIMIT + 1)
    require(len(data) == info.st_size)
    return data


def identifier(value):
    return (
        isinstance(value, str)
        and value not in ("AND", "OR", "WITH")
        and not value.startswith(("LicenseRef-", "DocumentRef-"))
        and re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9.-]*", value)
    )


def policy(data):
    terms = data.get("licence_allow")
    require(isinstance(terms, list) and terms and all(map(identifier, terms)))
    require(len(set(terms)) == len(terms))
    return sorted(terms)


def bounded(expression):
    require(isinstance(expression, str) and 0 < len(expression) <= 4096)
    require(re.fullmatch(r"[a-zA-Z0-9 ().-]+", expression))
    depth = 0
    for char in expression:
        depth += (char == "(") - (char == ")")
        require(0 <= depth <= 32)
    require(depth == 0)
    for token in expression.replace("(", " ").replace(")", " ").split():
        require(token in ("AND", "OR") or identifier(token))


def python_record(text):
    fields = {}
    previous = None
    for line in text.splitlines():
        if not line:
            break
        if line.startswith((" ", "\t")):
            require(
                previous
                not in (
                    "metadata-version",
                    "name",
                    "version",
                    "license-expression",
                    "license",
                )
            )
            continue
        key, sep, value = line.partition(":")
        require(sep and key == key.strip())
        previous = key.lower()
        if previous in (
            "metadata-version",
            "name",
            "version",
            "license-expression",
            "license",
        ):
            require(previous not in fields)
            fields[previous] = value.strip()
    require(fields.get("metadata-version") == "2.4" and "license" not in fields)
    return fields.get("name"), fields.get("version"), fields.get("license-expression")


def go_record(text, name, version):
    # A file header in a Go package cannot speak for its module.
    data = decode(text)
    require(data["spdxVersion"] == "SPDX-2.3")
    candidates = []
    for package in data["packages"]:
        references = [
            ref["referenceLocator"]
            for ref in package.get("externalRefs", [])
            if ref["referenceCategory"] == "PACKAGE-MANAGER"
            and ref["referenceType"] == "purl"
        ]
        if f"pkg:golang/{name}@{version}" in references:
            require(len(references) == 1)
            candidates.append(package)
    require(len(candidates) == 1)
    found = candidates[0]
    return found["name"], found["versionInfo"], found["licenseDeclared"]


def normalized(registry, name):
    require(isinstance(name, str) and name and name.isascii())
    if registry == "pypi":
        return re.sub(r"[-_.]+", "-", name.lower())
    return name.lower() if registry == "npm" else name


def read_package(root, row):
    require(set(row) == {"registry", "name", "version", "file", "sha256", "source"})
    registry, version = row["registry"], row["version"]
    require(registry in SOURCES and row["source"] == SOURCES[registry])
    name = normalized(registry, row["name"])
    require(
        re.fullmatch(r"[@a-zA-Z0-9_+./~-]+", name)
        and re.fullmatch(r"[a-zA-Z0-9_+.~-]+", version)
    )
    path = Path(row["file"])
    raw = read(root, path)
    require(hashlib.sha256(raw).hexdigest() == row["sha256"])
    text = raw.decode("utf-8")
    if registry == "cargo" and path.name == "Cargo.toml":
        package = tomllib.loads(text)["package"]
        own, number, expr = package["name"], package["version"], package["license"]
    elif (
        registry == "npm"
        and "node_modules" in path.parts
        and path.name == "package.json"
    ):
        package = decode(text)
        own, number, expr = package["name"], package["version"], package["license"]
    elif (
        registry == "pypi"
        and path.name == "METADATA"
        and path.parent.name.endswith(".dist-info")
    ):
        own, number, expr = python_record(text)
    elif registry == "golang" and path.name.endswith(".spdx.json"):
        own, number, expr = go_record(text, name, version)
    else:
        raise ValueError("unsupported package record")
    require(normalized(registry, own) == name and number == version)
    bounded(expr)
    return {
        "registry": registry,
        "name": name,
        "version": version,
        "expression": expr,
        "source": row["source"],
    }


def isolated(root):
    env = {
        "PATH": os.environ["PATH"],
        "CARGO_NET_OFFLINE": "true",
        "GIT_CONFIG_NOSYSTEM": "1",
    }
    for key in (
        "HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "XDG_CONFIG_HOME",
        "CARGO_HOME",
    ):
        folder = root / key.lower()
        folder.mkdir()
        env[key] = str(folder)
    config = root / "gitconfig"
    config.touch()
    env["GIT_CONFIG_GLOBAL"] = str(config)
    return env


def empty_package(folder, label, expression):
    (folder / "src").mkdir(parents=True)
    (folder / "src/lib.rs").touch()
    (folder / "Cargo.toml").write_text(
        f'[package]\nname={compact(label)}\nversion="1.0.0"\nedition="2024"\nlicense={compact(expression)}\n'
    )


def graph(root, packages, allow, day, revision):
    empty_package(root, "parent", allow[0])
    (root / "deny.toml").write_text(f"[licenses]\nallow={compact(allow)}\n")
    policy_id = digest("\n".join(allow))
    labels = {}
    with (root / "Cargo.toml").open("a") as out:
        out.write("[workspace]\n[dependencies]\n")
        for record in packages:
            key = "{registry}/{name}@{version}".format(**record)
            label = "pkg-" + digest(
                "\n".join(
                    [
                        day,
                        revision,
                        policy_id,
                        key,
                        record["source"],
                        record["expression"],
                    ]
                )
            )
            labels[label] = record
            empty_package(root / label, label, record["expression"])
            out.write(f'{label}={{path="{label}"}}\n')

    return labels


def publish(folder, data):
    require(data.get("complete") is True)
    encoded = compact(data).encode()
    require(len(encoded) <= LIMIT)
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        path = Path(temp) / "report"
        path.write_bytes(encoded)
        path.replace(folder / "licences.json")


def run(args, cwd, env=None):
    return subprocess.run(
        args,
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        check=False,
    )


def checked(args, cwd, env=None):
    result = run(args, cwd, env)
    require(result.returncode == 0)
    return result.stdout.decode().strip()


def installed_tools():
    tools = {}
    for command in ("cargo", "rustc", "cargo-deny"):
        found = shutil.which(command)
        require(found and Path(found).is_absolute())
        if Path(found).resolve().name == "rustup":
            found = checked(["rustup", "which", command], "/")
        tools[command] = found
    return tools


def evaluate(packages, allow, day, revision, tools):
    report, usable = attempt(packages, allow, day, revision, tools)
    if report is None:
        require(usable and len(usable) < len(packages))
        report, _ = attempt(usable, allow, day, revision, tools)
    require(report is not None)
    return report


def attempt(packages, allow, day, revision, tools):
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        root = Path(tmp).resolve()
        env = isolated(root)
        env["PATH"] = str(Path(tools["cargo"]).parent) + os.pathsep + env["PATH"]
        env["RUSTC"] = tools["rustc"]
        producer = checked([tools["cargo-deny"], "--version"], root, env)
        require(producer in VERSIONS)
        labels = graph(root, packages, allow, day, revision)
        checked([tools["cargo"], "generate-lockfile", "--offline"], root, env)
        result = run(
            [
                tools["cargo-deny"],
                "--frozen",
                "--format",
                "json",
                "--log-level",
                "debug",
                "check",
                "licenses",
            ],
            root,
            env,
        )
        require(result.returncode in (0, 4))
        events = []
        for line in (result.stdout + b"\n" + result.stderr).splitlines():
            if line.strip():
                event = decode(line)
                if event["type"] != "log":
                    events.append(event)
        require(events and events[-1]["type"] == "summary")
        counts = events[-1]["fields"]["licenses"]
        require(result.returncode == (4 if counts["errors"] else 0))
        require(all(e["type"] == "diagnostic" for e in events[:-1]))
        # Only a parser diagnostic for an exact generated package can exclude it.
        # A fresh call must account for the entire remaining graph.
        missing = set()
        for event in events[:-1]:
            fields = event["fields"]
            if fields["code"] in ("parse-error", "unlicensed", "empty-license-field"):
                (entry,) = fields["graphs"]
                label = entry["Krate"]["name"]
                require(label in labels and entry["Krate"]["version"] == "1.0.0")
                missing.add(label)
            else:
                require(
                    fields["code"]
                    in ("accepted", "rejected", "license-not-encountered")
                )
        if missing:
            return None, [
                record for label, record in labels.items() if label not in missing
            ]
        require(counts["errors"] + counts["helps"] == len(packages) + 1)
        return {
            "format": 1,
            "complete": True,
            "day": day,
            "revision": revision,
            "producer": producer,
            "allow": allow,
            "packages": packages,
            "code": result.returncode,
            "events": events,
        }, None


def prepare(index, base):
    root = Path.cwd()

    def git(*args):
        return checked(["git", *args], root)

    require(Path(git("rev-parse", "--show-toplevel")).resolve() == root)
    git_dir = Path(git("rev-parse", "--absolute-git-dir"))
    revision = git("rev-parse", "--verify", "HEAD")
    base_id = git("rev-parse", "--verify", "--end-of-options", base + "^{commit}")
    allow = policy(tomllib.loads(git("show", base_id + ":harness/declared.toml")))
    day = datetime.datetime.now(datetime.UTC).date().isoformat()
    data = decode(read(index.parent, index.name))
    require(isinstance(data, list) and 0 < len(data) <= 8192)
    packages = []
    seen = set()
    for row in data:
        key = (
            row["registry"],
            normalized(row["registry"], row["name"]),
            row["version"],
        )
        require(key not in seen)
        seen.add(key)
        try:
            packages.append(read_package(index.parent, row))
        except (OSError, KeyError, TypeError, ValueError):
            # Missing records remain unreported. The runner joins every lock independently.
            continue
    require(packages)
    report = evaluate(packages, allow, day, revision, installed_tools())
    require(revision == git("rev-parse", "--verify", "HEAD"))
    folder = git_dir / "harness"
    folder.mkdir(exist_ok=True)
    require(not folder.is_symlink())
    publish(folder, report)
    recorded = len(report["packages"])
    noun = "expression" if recorded == 1 else "expressions"
    print(f"Recorded {recorded} package {noun}, {len(data) - recorded} unavailable")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--base", required=True, help="the commit that supplies the existing allow list"
    )
    parser.add_argument(
        "index", type=Path, help="trusted local index of package metadata"
    )
    args = parser.parse_args()
    try:
        prepare(args.index.absolute(), args.base)
    except (OSError, KeyError, ValueError, TypeError, RecursionError):
        parser.exit(
            1,
            "Could not prepare a complete licence report. Check the store, policy and tools.\n",
        )
