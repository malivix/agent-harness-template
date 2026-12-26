"""Read a folder with the real parser of a language and print one common form. See README.md."""

import argparse
import collections
import json
import os
import shutil
import stat
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUILD = HERE / ".build"
OLDEST_PYTHON = (3, 14)
SHOWN_REFUSALS = 1000


class ToolError(Exception):
    """A tool is missing or did not do its work."""


def run(command, **options):
    try:
        return subprocess.run(command, check=False, **options)
    except FileNotFoundError as error:
        raise ToolError(f"{command[0]} is not installed") from error


def build(command, folder, **settings):
    # The output goes to stderr: stdout holds the form alone.
    done = run(command, cwd=folder, env=os.environ | settings, stdout=sys.stderr)
    if done.returncode != 0:
        raise ToolError(f"{' '.join(map(str, command))} failed with exit {done.returncode}")


def rust():
    folder, target = HERE / "readers" / "rust", BUILD / "rust"
    # A build folder in the user's settings must not win: two checkouts would share it.
    build(["cargo", "build", "--release", "--locked", "--quiet", "--target-dir", target], folder,
          CARGO_BUILD_BUILD_DIR=str(target))
    return [target / "release" / "engine-oracle-rust"]


def go():
    reader = BUILD / "go" / "reader"
    build(["go", "build", "-trimpath", "-o", reader, "."], HERE / "readers" / "go", GOTOOLCHAIN="local", GOWORK="off")
    return [reader]


def python():
    return [sys.executable, "-I", "-B", HERE / "readers" / "python" / "reader.py"]


def typescript():
    folder = HERE / "readers" / "typescript"
    wanted = json.loads((folder / "package.json").read_text())["dependencies"]["typescript"]
    installed = folder / "node_modules" / "typescript" / "package.json"
    if not installed.is_file() or json.loads(installed.read_text())["version"] != wanted:
        build(["pnpm", "install", "--frozen-lockfile", "--ignore-scripts", "--ignore-workspace"], folder)
    if shutil.which("node") is None:
        raise ToolError("node is not installed")
    return ["node", folder / "reader.mjs"]


LANGUAGES = {
    "rust": (rust, (".rs",)),
    "go": (go, (".go",)),
    "python": (python, (".py", ".pyi")),
    "typescript": (typescript, (".ts", ".mts", ".cts", ".tsx", ".js", ".mjs", ".cjs", ".jsx")),
}


def git(folder, *args):
    # A repository's own fsmonitor setting could start any program.
    return run(["git", "-C", folder, "-c", "core.fsmonitor=false", *args], capture_output=True)


def listed(folder):
    """The paths below `folder` as bytes, and who listed them."""
    inside = git(folder, "rev-parse", "--is-inside-work-tree").stdout.strip() == b"true"
    # In an ignored folder Git would list nothing, and nothing would look like an empty project.
    if inside and git(folder, "check-ignore", "--quiet", os.path.realpath(folder)).returncode != 0:
        done = git(folder, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate")
        if done.returncode != 0:
            raise ToolError(f"git ls-files failed: {done.stderr.decode(errors='replace').strip()}")
        return sorted(path for path in done.stdout.split(b"\0") if path), "git"
    paths, top = [], os.fsencode(folder)
    for place, folders, names in os.walk(top, onerror=unreadable):
        folders[:] = [name for name in folders if name != b".git"]
        paths += [os.path.relpath(os.path.join(place, name), top) for name in names]
    return sorted(paths), "walk"


def unreadable(error):
    raise ToolError(f"cannot list {error.filename}: {error.strerror}")


def why_skipped(folder, path):
    try:
        path.decode()
        mode = os.lstat(os.path.join(os.fsencode(folder), path)).st_mode
    except UnicodeDecodeError:
        return "the path is not UTF-8"
    except OSError as error:
        return error.strerror
    return "" if stat.S_ISREG(mode) else "no regular file"


def choose(folder, endings):
    paths, listed_by = listed(folder)
    chosen, skipped = [], []
    for path in paths:
        if not path.endswith(tuple(ending.encode() for ending in endings)):
            continue
        reason = why_skipped(folder, path)
        if reason:
            name = path.decode(errors="backslashreplace")
            file = {"kind": "file", "path": name, "status": "skipped", "line": 0, "reason": reason, "utf8": True}
            skipped.append(file)
        else:
            chosen.append(path)
    return chosen, skipped, listed_by


def lines(language, folder, mode):
    """The whole form, line by line as bytes. The end line comes only after a reader that ended well."""
    prepare, endings = LANGUAGES[language]
    reader = [str(part) for part in prepare()]
    version = run([*reader, "--version"], capture_output=True, text=True)
    if version.returncode != 0:
        raise ToolError(f"the reader does not start: {version.stderr.strip()}")
    chosen, skipped, listed_by = choose(folder, endings)
    parser = version.stdout.strip()
    head = {"kind": "reader", "language": language, "parser": parser, "mode": mode, "listed_by": listed_by}
    for record in (head, *skipped):
        yield encode(record)
    with subprocess.Popen([*reader, mode, str(folder)], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        # A reader takes the whole list before it prints, so this cannot block.
        try:
            process.stdin.write(b"\0".join(chosen))
            process.stdin.close()
        except BrokenPipeError:
            pass
        yield from process.stdout
    if process.returncode != 0:
        raise RuntimeError(f"the {language} reader failed with exit {process.returncode}")
    yield encode({"kind": "end", "files": len(chosen) + len(skipped)})


def encode(record):
    return json.dumps(record, ensure_ascii=False, separators=(",", ":")).encode() + b"\n"


def count(records):
    """Totals. A file without a line, or with two, is a fault of the reader."""
    started = time.monotonic()
    totals, files, refused = collections.Counter(), collections.Counter(), []
    result, paths = {}, set()
    for line in records:
        record = json.loads(line)
        kind = record["kind"]
        if kind == "reader":
            result.update(record)
        elif kind == "file":
            files[record["status"]] += 1
            paths.add(record["path"])
            if record["status"] != "read":
                refused.append({name: record[name] for name in ("path", "status", "line", "reason")})
        elif kind == "end":
            if not record["files"] == len(paths) == sum(files.values()):
                raise RuntimeError(f"{record['files']} files given, {len(paths)} answered")
        else:
            totals[kind] += 1
            if kind == "function":
                totals["closures"] += record["role"] == "closure"
                totals["decisions"] += record["decisions"]
                totals["deepest"] = max(totals["deepest"], record["depth"])
    result.update(kind="count", files=dict(files), **totals, seconds=round(time.monotonic() - started, 1))
    return result | {"refused": refused[:SHOWN_REFUSALS]}


def arguments():
    parser = argparse.ArgumentParser(prog="engine_oracle.py", description=__doc__)
    parser.add_argument("language", choices=LANGUAGES)
    parser.add_argument("folder")
    parser.add_argument("--facts", action="store_true", help="imports, calls, literals and types, not functions")
    parser.add_argument("--count", action="store_true", help="only the totals")
    chosen = parser.parse_args()
    if not chosen.folder or not os.path.isdir(chosen.folder):
        parser.error(f"no folder: {chosen.folder!r}")
    return chosen


def main():
    chosen = arguments()
    if sys.version_info < OLDEST_PYTHON:
        print("engine_oracle.py needs Python 3.14 or newer", file=sys.stderr)
        return 4
    records = lines(chosen.language, os.path.abspath(chosen.folder), "facts" if chosen.facts else "functions")
    try:
        for line in [encode(count(records))] if chosen.count else records:
            sys.stdout.buffer.write(line)
        sys.stdout.buffer.flush()
    except (ToolError, RuntimeError) as error:
        sys.stdout.buffer.flush()
        print(f"engine_oracle.py: {error}", file=sys.stderr)
        return 4 if isinstance(error, ToolError) else 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
