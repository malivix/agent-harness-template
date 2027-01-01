"""Record when an optional integer was present and what the function returned."""
import argparse
import json
import platform
import re
import subprocess
import tempfile
from pathlib import Path

from record_paths import PRINT, TOOLS, WRAP, digest, execute, local

HEAD = {
    "py": "def {}(value):",
    "go": "package main\n\nfunc {}(value int, ok bool) int {{",
    "rs": "fn {}(value: Option<i32>) -> i32 {{",
    "ts": "function {}(value: number | null): number {{",
}
PRESENT = {
    "py": 'print("present" if value is not None else "absent")',
    "go": 'if ok { println("present") } else { println("absent") }',
    "rs": 'println!("{}", if value.is_some() { "present" } else { "absent" });',
    "ts": 'console.log(value === null ? "absent" : "present");',
}
BODY = {
    "py": "    if value is None:\n        return {}\n    return value\n",
    "go": "    if !ok {{ return {} }}\n    return value\n}}\n",
    "rs": "    value.unwrap_or({})\n}}\n",
    "ts": "    return value ?? {};\n}}\n",
}


def source(lang, name, fallback, marked=False):
    marker = "    " + PRESENT[lang] + "\n" if marked else ""
    return HEAD[lang].format(name) + "\n" + marker + BODY[lang].format(fallback)


def integer(x):
    return type(x) is int and -(2**31) <= x < 2**31


def parse(text, lang):
    name = re.match(r"(?:package main\n\n)?(?:def|fn|func|function) ([a-z][a-z_0-9]{0,127})\(", text)
    literal = re.search(r"(?:return |unwrap_or\(|\?\? )(-?[0-9]{1,10})", text)
    if not name or not literal or name[1] in ("main", "print", "println", "console"):
        raise ValueError("expected a single optional integer function")
    value = int(literal[1])
    if not integer(value) or source(lang, name[1], value) != text:
        raise ValueError("unsupported source")
    return name[1], value


def argument(lang, x):
    if x is None:
        return {"py": "None", "go": "0, false", "ts": "null", "rs": "None"}[lang]
    if lang == "rs":
        return f"Some({x})"
    return f"{x}, true" if lang == "go" else str(x)


def examples(data):
    pairs = json.loads(data)
    if type(pairs) is not list or not 1 <= len(pairs) <= 256:
        raise ValueError("expected one to 256 tests")
    for pair in pairs:
        if (type(pair) is not list or len(pair) != 2 or not integer(pair[1])
                or pair[0] is not None and not integer(pair[0])):
            raise ValueError("expected a nullable integer and an integer result")
    return pairs


def check(lines, pairs, marked):
    width = 2 if marked else 1
    if len(lines) != width*len(pairs):
        raise ValueError("unexpected number of results")
    tests, calls = [], []
    for i, (x, expected) in enumerate(pairs):
        key = f"case-{i}"
        actual = lines[width*(i+1)-1]
        if actual != str(expected):
            raise ValueError("wrong return value")
        tests.append(dict(id=key, passed=True, observed=digest(actual.encode()), calls=1))
        if marked:
            flag = lines[2*i]
            if flag != ("absent" if x is None else "present"):
                raise ValueError("wrong input marker")
            calls.append(dict(id=0, test=key, steps=[(0, int(flag == "present"))], closed=True))
    return tests, calls


def record(root, path, suite, revision):
    lang = path.split(".")[-1]
    if lang not in HEAD or not re.fullmatch("[0-9a-f]{40}(?:[0-9a-f]{24})?", revision):
        raise ValueError("unsupported language or revision")
    data, inputs = local(root, path), local(root, suite)
    name, literal = parse(data.decode("ascii"), lang)
    pairs = examples(inputs)
    commands = [PRINT[lang].format(f"{name}({argument(lang, x)})") + ";" for x, _ in pairs]
    driver = "\n" + WRAP[lang].format("\n".join(commands)) + "\n"
    build = digest(Path(__file__).read_bytes() + Path(__file__).with_name("record_paths.py").read_bytes()
                   + json.dumps(TOOLS[lang]).encode())
    identity = dict(source=digest(data), suite=digest(inputs), revision=revision, build=build,
                    target=platform.system() + "-" + platform.machine())
    runs = {}
    for side in ("original", "copy", "recorded"):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            text = data.decode("ascii")
            if side != "original":
                (folder / "source").write_bytes(data)
                text = (folder / "source").read_bytes().decode("ascii")
                if parse(text, lang) != (name, literal):
                    raise ValueError("copy changed")
            marked = side == "recorded"
            if marked:
                text = source(lang, name, literal, True)
            tests, calls = check(execute(folder, lang, text + driver), pairs, marked)
            runs[side] = dict(input=identity, tests=tests, exit=0, finished=True)
    if local(root, path) != data or local(root, suite) != inputs:
        raise ValueError("inputs changed")
    return dict(format=1, path=path, suite=suite, function=name, line=3 if lang == "go" else 1,
                comparison_suite="optional-integer-v1", **runs, complete=True, count=len(calls), calls=calls)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("tests")
    args = parser.parse_args()
    rev = subprocess.check_output(["git", "rev-parse", "--verify", "HEAD"]).decode().strip()
    print(json.dumps(record(Path.cwd(), args.source, args.tests, rev)))
