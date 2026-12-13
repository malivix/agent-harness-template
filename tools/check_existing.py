"""Check retained settings and optional unit paths before installation."""

import argparse
import os
import re
import selectors
import stat
import subprocess
from pathlib import Path
from tempfile import NamedTemporaryFile, TemporaryDirectory
from time import monotonic
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[1]
RUNNER = ROOT / "runner/target/debug/harness"


def build_folder_command(packs):
    return ("init", "--from", ROOT, "--packs", packs, "--vcs", "none", "--layout", "folder",
            "--name", "sample", "--owner", "example", "--yes")


INIT = build_folder_command("core")
PROBES = {
    "gates.toml": ("check", "agents-md"),
    "quality.toml": ("verify", "fast", "--step", "agents-md"),
    "tools.toml": INIT,
}
FILE_BYTES = 1024 * 1024
SECONDS = 10
DIAGNOSTIC_BYTES = 4096


class TrialError(ValueError):
    """Keep local settings and parser messages out of reports."""

    def __init__(self, code, problem, remedy):
        super().__init__(f"{problem} (settings-{code})\nhelp: {remedy}")


def run(runner, folder, command):
    """Stop the runner if its diagnostic exceeds the buffer or the deadline."""
    args = [runner, *command]
    deadline = monotonic() + SECONDS
    error = bytearray()
    with selectors.DefaultSelector() as selector, subprocess.Popen(
        args, cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE, env={"PATH": os.defpath, "HOME": str(folder)},
    ) as process:
        try:
            selector.register(process.stderr, selectors.EVENT_READ)
            while True:
                left = deadline - monotonic()
                if left <= 0 or not selector.select(left):
                    raise subprocess.TimeoutExpired(args, SECONDS)
                part = os.read(process.stderr.fileno(), DIAGNOSTIC_BYTES + 1 - len(error))
                if not part:
                    break
                error.extend(part)
                if len(error) > DIAGNOSTIC_BYTES:
                    raise TrialError("diagnostic", "runner diagnostic too long",
                                     "inspect the settings in a private disposable copy")
            return process.wait(timeout=deadline - monotonic()), error
        finally:
            if process.poll() is None:
                process.kill()


def rejection(runner, name, data):
    """Return None on acceptance, or a location suffix (empty if no line is available).

    Only init sees tool settings. No verification loads a project gate.
    """
    with TemporaryDirectory(dir="/tmp") as work:
        folder = Path(work).resolve()
        target = folder / "harness" / name
        if name == "tools.toml":
            target.parent.mkdir()
        elif run(runner, folder, INIT)[0]:
            raise TrialError("setup", "cannot install the control", "check the runner and template")
        target.write_bytes(data)
        code, error = run(runner, folder, PROBES[name])
        if code == 0:
            return None
        match = re.match(re.escape(os.fsencode(target)) + rb"(:[0-9]+)?: ", error)
        if code != 3 or not match:
            raise TrialError("run", f"cannot confirm `harness/{name}`", "check the runner in a disposable copy")
        return (match[1] or b"").decode("ascii")


def check(runner, name, data):
    line = rejection(runner, name, data)
    if line is None and rejection(runner, name, b"[invalid\n") is None:
        raise TrialError("control", f"runner accepted a broken `{name}`", "check the runner build and command")
    return line


def report(results):
    failed = False
    for name, line in results.items():
        if line is None:
            print(f"parsed harness/{name}")
        else:
            failed = True
            print(f"runner rejected `harness/{name}{line}` (settings-format)")
            print("help: compare the file with the runner requirements before installation")
    return int(failed)


def read_file(directory, name):
    """Read only ordinary files inside the selected settings folder."""
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    try:
        fd = os.open(name, flags, dir_fd=directory)
    except FileNotFoundError:
        return None
    with os.fdopen(fd, "rb") as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise TrialError("input", f"unexpected type for `{name}`", "use a regular file")
        data = stream.read(FILE_BYTES + 1)
    if len(data) > FILE_BYTES:
        raise TrialError("size", f"`{name}` exceeds `{FILE_BYTES}` bytes", "review the complete file separately")
    return data


def snapshot(project):
    if not project.is_dir():
        raise TrialError("root", "missing project folder", "use the path to the project root")
    try:
        try:
            directory = os.open(project / "harness", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        except FileNotFoundError:
            return {}
        try:
            return {name: data for name in PROBES if (data := read_file(directory, name)) is not None}
        finally:
            os.close(directory)
    except OSError:
        raise TrialError("input", "cannot read the settings", "check access and use regular files without links") from None


UNIT_INIT = ("init", "--from", ROOT, "--vcs", "none", "--layout", "monorepo",
             "--name", "sample", "--owner", "example", "--yes")
# Match the candidate folders in runner/src/scaffold/detect.rs.
SKIPPED = {"vendor", "third_party", "target", "node_modules", "__pycache__"}
UNIT_DEPTH = 2
ENTRY_LIMIT = 100_000
MARKER_LIMIT = 4096
REPORT_LIMIT = 5


# The template's step contract (harness.md section 5), independent of the selected binary.
STEP_FILES = ("gates.toml", "tools.toml")
STEP_TIMEOUT_S = 3600
STEP_HELP = {
    "step-timeout": f"review `timeout_s` above `{STEP_TIMEOUT_S}` seconds with the owner",
    "pin": "match the step's `tool` to a row under `[tool]` in `tools.toml`",
    "ci-only": "check `defer_to_ci` for the step that requires a CI-only tool",
}


def load_toml_reader(option):
    try:
        import tomllib
    except ImportError:
        raise TrialError("python", "missing `tomllib`", f"use Python `3.11` or later for `{option}`") from None
    return tomllib


def read_retained_tables(inputs, results):
    """Keep the other file available when the runner and Python reject one file."""
    tomllib = load_toml_reader("--step-settings")
    tables = {}
    for name in STEP_FILES:
        if name not in inputs:
            continue
        try:
            tables[name] = tomllib.loads(inputs[name].decode("utf-8-sig"))
        except (ValueError, RecursionError, OverflowError):
            if results[name] is None:
                raise TrialError("step-input", f"cannot read accepted `{name}`",
                                 "compare the runner and Python TOML versions") from None
    return tables


# Match runner/src/walk.rs. Only the Python pack uses !new to omit a whole step.
ROOT_SKIPS = {"target", ".git", ".harness", ".artifacts", ".worktrees", ".claude/worktrees"}
CACHE_NAMES = {"node_modules", ".venv", "__pycache__"}


def find_python_units(markers):
    names = marker_names("python")
    hits = {path.parent for path in markers if path.name.casefold() in names} or {Path()}
    return {path for path in hits if not hits.intersection(path.parents)}


def scan_python_code(project, markers):
    """Retain one bit per Python unit. Read names and file types only."""
    found = set()
    count = 0

    def visit(root, relative, directory):
        nonlocal count
        with os.scandir(directory) as entries:
            for entry in entries:
                count += 1
                if count > ENTRY_LIMIT:
                    raise TrialError("preview", "source scan limit reached", "check a disposable installation")
                if entry.name.endswith(".py") and entry.is_file(follow_symlinks=False):
                    return True
                if not entry.is_dir(follow_symlinks=False) or entry.name in CACHE_NAMES:
                    continue
                path = relative / entry.name
                if str(path) in ROOT_SKIPS or (root / path / "CACHEDIR.TAG").is_file():
                    continue
                if (root / path / "harness/project.toml").is_file():
                    continue
                child = os.open(entry.name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=directory)
                try:
                    if visit(root, path, child):
                        return True
                finally:
                    os.close(child)
        return False

    try:
        for unit in find_python_units(markers):
            root = project / unit
            directory = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                if visit(root, Path(), directory):
                    found.add(unit)
            finally:
                os.close(directory)
    except (OSError, RecursionError):
        raise TrialError("preview", "cannot scan Python files", "use a stable readable copy") from None
    return found


def preview_settings(runner, packs, markers, names, code):
    """Generate the selected defaults without copying any project files."""
    if any(not re.fullmatch(r"[a-z0-9_-]+", name) for name in packs.split(",")):
        raise TrialError("preview", "invalid pack list", "use pack names separated by commas without spaces")
    with TemporaryDirectory(dir="/tmp") as work:
        folder = Path(work).resolve()
        if markers:
            # A nested setup.py can belong to a cache or a separate project.
            # Only a selected Python unit needs its own Python source marker.
            selected = {path for path in markers if path.suffix != ".py" or path.parent in code}
            copy_markers(folder, selected, names)
        for unit in code:
            with NamedTemporaryFile(dir=folder / unit, suffix=".py", delete=False):
                pass
        if run(runner, folder, build_folder_command(packs))[0]:
            raise TrialError("preview", "cannot generate pack settings", "check the pack names, runner and template")
        defaults = snapshot(folder)
        if defaults.keys() != PROBES.keys():
            raise TrialError("preview", "incomplete pack settings", "check the runner and template")
        return defaults


def apply_pin_defaults(key, row):
    """Apply the defaults from check_row and install_of in runner/src/config/tools.rs."""
    pin = dict(row)
    pin.setdefault("ci_only", False)
    pin.setdefault("version_args", ["--version"])
    pin.setdefault("install", "binary" if "url" in row else "cargo")
    if pin["install"] in ("npm", "pypi", "go"):
        pin.setdefault("package", key)
    return pin


def compare_pins(local, pins):
    for index, (key, row) in enumerate(local.items(), 1):
        if key in pins:
            left = apply_pin_defaults(key, row)
            right = apply_pin_defaults(key, pins[key])
            fields = sorted(field for field in left.keys() | right.keys() if left.get(field) != right.get(field))
            if fields:
                yield index, fields


PIN_FIELDS = {"version", "source", "ci_only", "install", "package", "sha256", "url", "version_args"}


def validate_tool_rows(tables):
    """Only known field names may appear in the report."""
    pins = tables["tools.toml"].get("tool")
    if not isinstance(pins, dict) or not all(
        isinstance(row, dict) and {"version", "source"} <= row.keys() <= PIN_FIELDS for row in pins.values()
    ):
        raise TrialError("preview", "cannot compare tool rows", "check the runner and template")
    return pins


def report_preview(defaults, inputs, tables, results):
    for name in results:
        if name not in inputs:
            print(f"preview supplies `{name}`")
    if "tools.toml" not in inputs or results["tools.toml"] is not None:
        return
    shadowed = {"tools.toml": defaults["tools.toml"]}
    pins = validate_tool_rows(read_retained_tables(shadowed, {"tools.toml": None}))
    local = validate_tool_rows(tables)
    shared = len(local.keys() & pins.keys())
    noun = "row" if shared == 1 else "rows"
    print(f"compared {shared} shared tool {noun}")
    changes = list(compare_pins(local, pins))
    for index, fields in changes[:REPORT_LIMIT]:
        names = ", ".join(f"`{field}`" for field in fields)
        print(f"tool row `{index}` differs in {names} (settings-override)")
    if changes:
        print(f"help: compare the local rows with the pack defaults (`{len(changes)}` total)")


TIERS = ("fast", "full", "scheduled")
STEP_HEADER = re.compile(rb"(?m)^\[\[(" + "|".join(TIERS).encode("ascii") + rb")\]\]\r?$")


def read_ordered_steps(data):
    """Read the layout from pack/merge.rs. Let the full parser handle other TOML."""
    import tomllib
    if b'"""' in data or b"'''" in data:
        raise ValueError
    headers = STEP_HEADER.finditer(data)
    header = next(headers, None)
    if header is None:
        raise ValueError
    preamble = tomllib.loads(data[:header.start()].decode("utf-8-sig"))
    if preamble.keys() - {"repo", "version"}:
        raise ValueError
    previous = 0
    number = 0
    while header:
        tier = header[1].decode("ascii")
        rank = TIERS.index(tier)
        if rank < previous:
            raise ValueError
        number = number + 1 if rank == previous else 1
        previous = rank
        start = header.start()
        header = next(headers, None)
        stop = header.start() if header else len(data)
        block = tomllib.loads(data[start:stop].decode())
        if block.keys() != {tier} or len(block[tier]) != 1:
            raise ValueError
        yield f"tier `{tier}` step `{number}`", block[tier][0]


def inspect_settings(inputs, results):
    """Compare only after whole-file runner checks. Discard partial results on fallback."""
    tool_input = {"tools.toml": inputs["tools.toml"]} if "tools.toml" in inputs else {}
    tools = read_retained_tables(tool_input, results)
    settings = tools.get("tools.toml", {})
    data = inputs.get("gates.toml")
    if data is not None and results["gates.toml"] is None:
        try:
            comparison = compare_steps(data, settings)
            return tools, set(tools) | {"gates.toml"}, comparison
        except (ValueError, RecursionError, OverflowError):
            pass
    gates = read_retained_tables({"gates.toml": data} if data is not None else {}, results)
    comparison = compare_steps(gates.get("gates.toml", {}), settings)
    return tools, set(tools) | set(gates), comparison


def enumerate_steps(gates):
    for tier in TIERS:
        rows = gates.get(tier, [])
        if isinstance(rows, list):
            for number, row in enumerate(rows, 1):
                if isinstance(row, dict):
                    yield f"tier `{tier}` step `{number}`", row


class StepComparison(NamedTuple):
    references: int
    unsupported_keys: int
    findings: "dict[str, list[str]]"
    totals: "dict[str, int]"


def compare_steps(gates, settings):
    pins = settings.get("tool")
    findings = {kind: [] for kind in STEP_HELP}
    totals = dict.fromkeys(STEP_HELP, 0)
    references = 0

    def record(kind, location):
        totals[kind] += 1
        if totals[kind] <= REPORT_LIMIT:
            findings[kind].append(location)

    steps = read_ordered_steps(gates) if isinstance(gates, bytes) else enumerate_steps(gates)
    for location, row in steps:
        timeout = row.get("timeout_s")
        if type(timeout) is int and timeout > STEP_TIMEOUT_S:
            record("step-timeout", location)
        key = row.get("tool")
        if not isinstance(pins, dict) or not isinstance(key, str):
            continue
        references += 1
        pin = pins.get(key)
        if not isinstance(pin, dict):
            record("pin", location)
        elif pin.get("ci_only") is True and row.get("defer_to_ci") is not True:
            record("ci-only", location)

    return StepComparison(references, len(settings.keys() - {"tool"}), findings, totals)


def report_steps(available, comparison, results):
    """Use only fixed labels and positions. Names and values can contain private text."""
    for name in STEP_FILES:
        if name not in available:
            reason = "unreadable" if name in results else "no retained"
            print(f"tool comparison unavailable ({reason} `{name}`)")

    if comparison.unsupported_keys:
        noun = "key" if comparison.unsupported_keys == 1 else "keys"
        print(f"found `{comparison.unsupported_keys}` unsupported top-level {noun} in `tools.toml` (settings-tool-keys)")
        print("help: review entries outside `[tool]` with the owner")
    for kind, positions in comparison.findings.items():
        if positions:
            for position in positions:
                print(f"{position} (settings-{kind})")
            print(f"help: {STEP_HELP[kind]} (`{comparison.totals[kind]}` total)")
    if comparison.unsupported_keys or any(comparison.findings.values()):
        return 1
    if all(name in available and results[name] is None for name in STEP_FILES):
        noun = "reference" if comparison.references == 1 else "references"
        print(f"checked {comparison.references} tool {noun}")
    return 0


def marker_names(pack="*"):
    tomllib = load_toml_reader("--unit-paths")
    names = {}
    try:
        for path in (ROOT / "packs").glob(f"{pack}/pack.toml"):
            with path.open("rb") as stream:
                data = stream.read(FILE_BYTES + 1)
            if len(data) > FILE_BYTES:
                raise ValueError
            for name in tomllib.loads(data.decode())["pack"]["detect"]:
                if not isinstance(name, str) or Path(name).name != name or name in {"", ".."}:
                    raise ValueError
                names[name.casefold()] = name
        if not names:
            raise ValueError
    except (OSError, ValueError, KeyError, TypeError, RecursionError):
        raise TrialError("packs", "cannot read pack markers", "check the template and its pack definitions") from None
    return names


def scan_markers(project, names):
    """Keep only marker locations. Never read or copy the project's manifests."""
    paths = set()
    count = 0

    def visit(directory, relative):
        nonlocal count
        with os.scandir(directory) as entries:
            for entry in entries:
                count += 1
                if count > ENTRY_LIMIT:
                    raise TrialError("unit-size", "unit scan limit reached", "review the complete layout separately")
                path = relative / entry.name
                if entry.name.startswith(".") or entry.name in SKIPPED:
                    continue
                is_candidate = len(path.parts) <= UNIT_DEPTH
                if entry.is_symlink() and (is_candidate or entry.name.casefold() in names):
                    raise TrialError("unit-input", "linked unit input", "use a stable copy without links")
                if is_candidate and entry.is_dir(follow_symlinks=False):
                    descend(entry.name, path, directory)
                elif entry.name.casefold() in names and entry.is_file(follow_symlinks=False):
                    record(directory, path)

    def record(directory, path):
        # Respect the source file system when the marker differs only in case.
        name = names[path.name.casefold()]
        try:
            status = os.stat(name, dir_fd=directory, follow_symlinks=False)
        except FileNotFoundError:
            return
        if stat.S_ISREG(status.st_mode):
            str(path).encode("utf-8")
            # SETUP.PY can select the pack without matching the runner's *.py glob.
            paths.add(path)
        if len(paths) > MARKER_LIMIT:
            raise TrialError("unit-size", "too many pack markers", "review the complete layout separately")

    def descend(name, path, parent):
        directory = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)
        try:
            visit(directory, path)
        finally:
            os.close(directory)

    try:
        descend(project, Path(), None)
    except (OSError, UnicodeError):
        raise TrialError("unit-input", "cannot scan units", "check access and use a stable copy without links") from None
    return paths


def split_units(folder):
    """Match the current pack prefix literally. Never execute a generated setup command."""
    import tomllib
    try:
        with (folder / "harness/project.toml").open("rb") as stream:
            data = stream.read(FILE_BYTES + 1)
        if len(data) > FILE_BYTES:
            raise TrialError("unit-size", "generated project exceeds `1 MiB`", "review the complete layout separately")
        project = tomllib.loads(data.decode())
        units = project.get("unit", [])
        setup = project["ci"]["setup"]
        if not isinstance(units, list) or not isinstance(setup, list):
            raise TypeError
        if not all(isinstance(line, str) for line in setup):
            raise TypeError
        paths = [unit["path"] for unit in units]
        return len(paths), affected_units(paths, setup)
    except (OSError, KeyError, TypeError, RecursionError, tomllib.TOMLDecodeError, UnicodeError):
        raise TrialError("unit-output", "cannot read generated units", "check the runner and template") from None


def affected_units(paths, setup):
    return [index for index, path in enumerate(paths, 1)
            if re.search(r"[ \t]", path) and any(line.startswith(f"cd {path} && ") for line in setup)]


def copy_markers(folder, markers, names):
    try:
        for marker in markers:
            path = folder / marker
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch(exist_ok=False)
        # Two distinct parents on the source volume can become one in /tmp.
        if scan_markers(folder, names) != markers:
            raise FileExistsError
    except (FileExistsError, NotADirectoryError):
        raise TrialError("unit-copy", "temporary layout differs from the source",
                         "use a system that preserves all folder names") from None


def check_units(runner, markers, names):
    with TemporaryDirectory(dir="/tmp") as work:
        folder = Path(work).resolve()
        copy_markers(folder, markers, names)
        code, error = run(runner, folder, UNIT_INIT)
        if code == 3 and error.startswith(b"harness/gates.toml:") and b"must be kebab case" in error:
            return TrialError("unit-name", "runner rejected a generated step ID",
                              "check unit names in a disposable copy before installation")
        if code:
            raise TrialError("unit-init", "cannot install the layout", "check `init` in a disposable copy")
        return split_units(folder)


def report_units(result):
    if isinstance(result, TrialError):
        print(result)
        return 1
    count, split = result
    if len(split) > REPORT_LIMIT:
        print(f"{len(split)} affected units. Showing the first {REPORT_LIMIT}.")
    for index in split[:REPORT_LIMIT]:
        print(TrialError("unit-path", f"unquoted space or tab in CI setup for unit `{index}`",
                         "check the corresponding `[[unit]]` in a disposable install before using CI"))
    if not split:
        noun = "unit" if count == 1 else "units"
        print(f"checked {count} {noun} for unquoted spaces and tabs in CI folder changes")
    return int(bool(split))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--runner", type=Path, default=RUNNER, help="absolute path to the trusted runner")
    parser.add_argument("--unit-paths", action="store_true", help="also try pack detection with empty markers")
    parser.add_argument("--step-settings", action="store_true", help="compare step limits and tool pins (Python 3.11+)")
    parser.add_argument("--preview-packs", help="preview a folder installation with comma-separated packs (Python 3.11+)")
    args = parser.parse_args()
    project = args.project
    try:
        if not args.runner.is_absolute():
            raise TrialError("runner", "relative runner path", "use the absolute path to the trusted runner")
        inputs = snapshot(project)
        packs = args.preview_packs
        if packs is not None:
            load_toml_reader("--preview-packs")
        is_layout_needed = packs is not None and "gates.toml" not in inputs
        is_python_scan_needed = is_layout_needed and "python" in packs.split(",")
        names = marker_names() if args.unit_paths or is_layout_needed else {}
        markers = scan_markers(project, names) if names else set()
        code = scan_python_code(project, markers) if is_python_scan_needed else set()
        defaults = {}
        if packs is not None:
            defaults = preview_settings(args.runner, packs, markers if is_layout_needed else set(), names, code)
        combined = {**defaults, **inputs}
        results = {name: check(args.runner, name, data) for name, data in combined.items()}
        if args.step_settings or defaults:
            tools, available, comparison = inspect_settings(combined, results)
        units = check_units(args.runner, markers, names) if args.unit_paths and markers else None
        if is_python_scan_needed and scan_python_code(project, markers) != code:
            raise TrialError("changed", "Python source presence changed", "repeat with a stable copy")
        if names and scan_markers(project, names) != markers:
            raise TrialError("changed", "pack markers changed during the trial", "repeat with a stable copy")
        if snapshot(project) != inputs:
            raise TrialError("changed", "settings changed during the trial", "repeat with a stable copy")
        if defaults:
            report_preview(defaults, inputs, tools, results)
    except TrialError as error:
        print(error)
        return 2
    except subprocess.TimeoutExpired:
        print(f"runner exceeded `{SECONDS}` seconds (settings-timeout)\nhelp: retry with a release build in a private copy")
        return 2
    except (OSError, subprocess.SubprocessError):
        print("cannot complete the trial (settings-runner)\nhelp: build the runner and check temporary storage")
        return 2
    if not inputs:
        print("no retained settings in scope")
    if args.unit_paths and not markers:
        print("no pack markers in scope")
    return max(
        report(results),
        report_steps(available, comparison, results) if args.step_settings or defaults else 0,
        report_units(units) if units else 0,
    )


if __name__ == "__main__":
    raise SystemExit(main())
