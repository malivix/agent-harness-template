"""Count visits to a work block in examples of a maximum property."""
import argparse
import json
import platform
import re
import subprocess
import tempfile
from pathlib import Path

from record_paths import PRINT, TOOLS, WRAP, digest, execute, local

HEADER = {
    "py": "def {}(size, seed):",
    "rs": "fn {}(size: i32, seed: i32) -> i32 {{",
    "ts": "function {}(size: number, seed: number): number {{",
    "go": "package main\n\nfunc {}(size int, seed int) int {{",
}
DECLARE = {"py": "{} = {}", "ts": "let {} = {};", "rs": "let mut {} = {};", "go": "{} := {}"}
LOOP = {"py": "for {i} in range(size):", "rs": "for {i} in 0..size {{",
        "ts": "for (let {i} = 0; {i} < size; {i}++) {{", "go": "for {i} := 0; {i} < size; {i}++ {{"}
FORMS = {"constant": (), "linear": ("i",), "quadratic": ("i", "j")}


def source(lang, name, form, marked=False):
    lines = [HEADER[lang].format(name), "    " + DECLARE[lang].format("value", "seed")]
    if marked:
        lines.append("    " + DECLARE[lang].format("hits", "0"))
    pad = "    "
    for i in FORMS[form]:
        lines.append(pad + LOOP[lang].format(i=i))
        pad += "    "
    if marked:
        lines.append(pad + "hits += 1;")
    index = "size - 1" if form == "constant" else FORMS[form][-1]
    op = {"ts": "Math.max", "rs": "i32::max"}.get(lang, "max")
    lines.append(pad + f"value = {op}(value, {index});")
    if lang != "py":
        for _ in FORMS[form]:
            pad = pad[:-4]
            lines.append(pad + "}")
    if marked:
        lines.append("    " + PRINT[lang].format("hits") + ";")
    lines.append("    return value;")
    if lang != "py":
        lines.append("}")
    return "\n".join(lines) + "\n"


def parse(data, lang):
    text = data.decode("ascii")
    match = re.match(r"(?:package main\n\n)?(?:def|fn|func|function) ([a-z][a-z_0-9]{0,127})\(", text)
    if not match or match[1] in ("main", "max", "range", "print", "println", "console"):
        raise ValueError("expected one named maximum function")
    for form in FORMS:
        exact = source(lang, match[1], form)
        if text in (exact, exact + "\n", exact.replace("return value;", "return (value);")):
            return match[1], form
    raise ValueError("unsupported property function")


def cases(data):
    suite = json.loads(data)
    if type(suite) is not dict or set(suite) != {"sizes", "seeds"}:
        raise ValueError("expected a size series and seed list")
    sizes, seeds = suite["sizes"], suite["seeds"]
    if (type(sizes) is not list or not 3 <= len(sizes) <= 8
            or not all(type(n) is int and 1 <= n <= 128 for n in sizes)
            or any(b != 2*a for a, b in zip(sizes, sizes[1:]))):
        raise ValueError("expected three or more doubling sizes up to 128")
    if (type(seeds) is not list or not 1 <= len(seeds) <= 32
            or not all(type(x) is int and 0 <= x < 2**31 for x in seeds)
            or len(set(seeds)) != len(seeds)):
        raise ValueError("expected distinct nonnegative integer seeds")
    return [(n, x) for n in sizes for x in seeds]


def observations(lines, pairs, marked):
    width = 2 if marked else 1
    if len(lines) != width*len(pairs):
        raise ValueError("incomplete observations")
    calls, tests = [], []
    for i, (n, seed) in enumerate(pairs):
        key = f"case-{i}"
        value = lines[width*(i+1)-1]
        if value != str(max(seed, n-1)):
            raise ValueError("property failed")
        tests.append(dict(id=key, passed=True, observed=digest(value.encode()), calls=1))
        if marked:
            count = lines[2*i]
            if not count.isdecimal() or not 1 <= int(count) <= n*n:
                raise ValueError("invalid work count")
            calls.append(dict(test=key, id=0, steps=[(0, int(count))], closed=True))
    return tests, calls


def record(root, path, suite, revision):
    lang = path.split(".")[-1]
    if lang not in HEADER or not re.fullmatch("[0-9a-f]{40}(?:[0-9a-f]{24})?", revision):
        raise ValueError("unsupported language or revision")
    data, inputs = local(root, path), local(root, suite)
    name, form = parse(data, lang)
    pairs = cases(inputs)
    driver = [PRINT[lang].format(f"{name}({n}, {x})") + ";" for n, x in pairs]
    commands = "\n" + WRAP[lang].format("\n".join(driver)) + "\n"
    build = digest(Path(__file__).read_bytes() + Path(__file__).with_name("record_paths.py").read_bytes()
                   + json.dumps(TOOLS[lang]).encode())
    identity = dict(source=digest(data), suite=digest(inputs), revision=revision, build=build,
                    target=platform.system() + "-" + platform.machine())
    runs = {}
    for side in ("original", "copy", "recorded"):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            program = data.decode("ascii")
            if side != "original":
                (folder / "source").write_bytes(data)
                copy = (folder / "source").read_bytes()
                if copy != data:
                    raise ValueError("source changed")
                program = copy.decode("ascii")
            if side == "recorded":
                program = source(lang, name, form, True)
                if b"return (value);" in data:
                    program = program.replace("return value;", "return (value);")
            lines = execute(folder, lang, program + commands)
            tests, calls = observations(lines, pairs, side == "recorded")
            runs[side] = dict(input=identity, tests=tests, exit=0, finished=True)
    if local(root, path) != data or local(root, suite) != inputs:
        raise ValueError("inputs changed")
    return dict(format=1, path=path, suite=suite, function=name, line=3 if lang == "go" else 1,
                comparison_suite="sized-seeds-v1", **runs, complete=True, count=len(calls), calls=calls)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("tests")
    args = parser.parse_args()
    rev = subprocess.check_output(["git", "rev-parse", "--verify", "HEAD"]).decode().strip()
    print(json.dumps(record(Path.cwd(), args.source, args.tests, rev)))
