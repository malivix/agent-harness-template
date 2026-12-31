"""Measure initial JavaScript transfers from a trusted local esbuild output tree."""

import argparse
import fcntl
import hashlib
import json
import os
import re
import stat
import subprocess
import tempfile
from pathlib import Path

GZIP = "/usr/bin/gzip"


def require(ok):
    if not ok:
        raise ValueError("unusable script metadata")


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result)
        result[key] = value
    return result


def plain(name):
    return (
        isinstance(name, str)
        and 0 < len(name) <= 512
        and all(part not in ("", ".", "..") for part in name.split("/"))
        and "\\" not in name
        and re.fullmatch(r"[a-zA-Z0-9._+/-]+", name) is not None
    )


def sizes(root, name, expected, work):
    require(plain(name) and name.endswith((".js", ".mjs", ".cjs")))
    require(type(expected) is int and 0 < expected <= 128 * 1024 * 1024)
    work.spend(expected, 1, 0)
    fd = os.open(root, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        parts = name.split("/")
        for part in parts[:-1]:
            child = os.open(part, os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
            os.close(fd)
            fd = child
        source = os.open(
            parts[-1], os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=fd
        )
    finally:
        os.close(fd)
    with os.fdopen(source, "rb") as stream, tempfile.TemporaryFile() as output:
        start = os.fstat(source)
        require(stat.S_ISREG(start.st_mode) and start.st_size == expected)
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
        stream.seek(0)
        subprocess.run(
            [GZIP, "-9", "-n", "-c"],
            stdin=stream,
            stdout=output,
            stderr=subprocess.DEVNULL,
            check=True,
            env={"LC_ALL": "C"},
        )
        end = os.fstat(source)
        require(
            start.st_mtime_ns == end.st_mtime_ns
            and start.st_ctime_ns == end.st_ctime_ns
            and end.st_size == expected
        )
        require(output.tell() > 0)
        return {"path": name, "raw": expected, "gzip": output.tell(), "sha256": digest}


def reachable(outputs, roots, work):
    stack = list(roots)
    seen = set()
    while stack:
        name = stack.pop()
        if name in seen:
            continue
        require(plain(name))
        seen.add(name)
        links = outputs[name]["imports"]
        require(isinstance(links, list))
        work.spend(0, 0, len(links) + 1)
        for edge in links:
            require(isinstance(edge, dict) and isinstance(edge.get("path"), str))
            if edge["kind"] == "dynamic-import":
                continue
            require(
                edge["kind"] == "import-statement"
                and edge.get("external", False) is False
            )
            stack.append(edge["path"])
    return sorted(seen)


class Work:
    def __init__(self):
        self.remaining = 512 << 20
        self.transfers = 8192
        self.visits = 500000

    def spend(self, size, files, visits):
        self.remaining -= size
        self.transfers -= files
        self.visits -= visits
        if min(self.remaining, self.transfers, self.visits) < 0:
            raise OverflowError("build exceeds the input limit")


def decode(data):
    require(0 < len(data) <= 8388608)
    obj = json.loads(data.decode("utf8"), object_pairs_hook=unique)
    require(isinstance(obj, dict))
    return obj


def collect(root, metadata, entries, work):
    outputs = decode(metadata)["outputs"]
    require(isinstance(outputs, dict) and len(outputs) <= 8192)
    starts = {}
    for name, row in outputs.items():
        require(isinstance(row, dict))
        if "entryPoint" in row:
            require(isinstance(row["entryPoint"], str))
            starts.setdefault(row["entryPoint"], []).append(name)
    pages = []
    known = {}
    transfers = []
    for entry, sources in entries.items():
        ids = None
        try:
            require(all(len(starts[source]) == 1 for source in sources))
            files = reachable(outputs, [starts[source][0] for source in sources], work)
            for name in files:
                if name not in known:
                    known[name] = None
                    record = sizes(root, name, outputs[name]["bytes"], work)
                    known[name] = len(transfers)
                    transfers.append(record)
                require(known[name] is not None)
            ids = [known[name] for name in files]
        except (ValueError, TypeError, KeyError, OSError):
            # A missing transfer invalidates every page using it.
            pass
        pages.append({"entry": entry, "files": ids})
    return transfers, pages


def read(path):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as stream:
        info = os.fstat(fd)
        require(stat.S_ISREG(info.st_mode) and info.st_size <= 8388608)
        data = stream.read(8388609)
        require(len(data) == info.st_size)
        return data


def fields(obj, keys):
    require(isinstance(obj, dict) and set(obj) == set(keys.split()))


def settings(build, revision, compressor):
    fields(build, "revision version target options entries")
    require(build["revision"] == revision)
    require(re.fullmatch(r"\d+\.\d+\.\d+", build["version"]))
    require(plain(build["target"]) and "/" not in build["target"])
    args = build["options"]
    require(
        isinstance(args, list)
        and all(isinstance(s, str) and s.strip() and s.isprintable() for s in args)
    )
    return {
        "bundler": "esbuild",
        "version": build["version"],
        "target": build["target"],
        "options": args,
        "compressor": compressor,
        "flags": ["-9", "-n", "-c"],
    }


def prepare(index):
    require(stat.S_ISDIR(index.parent.lstat().st_mode))
    spec = decode(read(index))
    fields(spec, "format complete head bases builds")
    require(
        type(spec["format"]) is int and spec["format"] == 1 and spec["complete"] is True
    )
    head, bases, builds = [spec[k] for k in ("head", "bases", "builds")]
    require(
        isinstance(bases, list)
        and 1 <= len(bases) <= 4
        and len(set(bases)) == len(bases)
    )
    revisions = [head, *bases]
    require(
        all(
            re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", rev)
            and len(rev) == len(head)
            for rev in revisions
        )
    )
    require(isinstance(builds, list) and len(builds) == len(revisions))
    compressor = subprocess.check_output(
        [GZIP, "--version"], stderr=subprocess.STDOUT, env={"LC_ALL": "C"}, text=True
    ).splitlines()[0]
    require("gzip " in compressor)
    rows = []
    work = Work()
    for rev, build in zip(revisions, builds, strict=True):
        config = settings(build, rev, compressor)
        require(not rows or rows[0]["settings"] == config)
        entries = build["entries"]
        require(isinstance(entries, dict) and len(entries) <= 1024)
        for entry, sources in entries.items():
            require(
                plain(entry) and isinstance(sources, list) and 0 < len(sources) <= 1024
            )
            require(entry in sources)
            require(
                all(plain(s) for s in sources) and len(set(sources)) == len(sources)
            )
        root = index.parent / rev
        require(stat.S_ISDIR(root.lstat().st_mode))
        files, pages = collect(root, read(root / "meta.json"), entries, work)
        rows.append(
            {"revision": rev, "settings": config, "files": files, "pages": pages}
        )
    return {"format": 1, "complete": True, "head": head, "bases": bases, "builds": rows}


def export(index, folder):
    require(stat.S_ISDIR(folder.lstat().st_mode))
    fd = os.open(
        folder / "scripts.lock",
        os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK,
        0o600,
    )
    with os.fdopen(fd, "wb"):
        require(stat.S_ISREG(os.fstat(fd).st_mode))
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        pending = folder / "scripts.pending"
        # Readers must ignore a previous result even if the build IDs match.
        pending.mkdir(exist_ok=True)
        require(stat.S_ISDIR(pending.lstat().st_mode))
        publish(index, folder)
        pending.rmdir()


def publish(index, folder):
    payload = json.dumps(prepare(index), separators=(",", ":")).encode()
    require(len(payload) <= 8388608)
    require(stat.S_ISDIR(folder.lstat().st_mode))
    target = folder / "scripts.json"
    with tempfile.NamedTemporaryFile(dir=folder, delete=False) as stream:
        temp = Path(stream.name)
        try:
            stream.write(payload)
            stream.flush()
            os.fsync(stream.fileno())
            stream.close()
            temp.replace(target)
        finally:
            temp.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("index", type=Path)
    parser.add_argument("folder", type=Path, help="trusted Git builds directory")
    args = parser.parse_args()
    try:
        export(args.index, args.folder)
    except (
        OSError,
        ValueError,
        OverflowError,
        TypeError,
        KeyError,
        IndexError,
        RecursionError,
        subprocess.CalledProcessError,
    ):
        parser.error(
            "cannot export script sizes, check the build index, outputs and gzip"
        )


if __name__ == "__main__":
    main()
