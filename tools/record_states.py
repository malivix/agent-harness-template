"""Record attempts to move between states in a small standalone table."""
import argparse
import json
import platform
import re
import subprocess
import tempfile
from pathlib import Path

from record_paths import PRINT, TOOLS, WRAP, digest, execute, local

HEADER = {
    "py": "def {}(state, event):",
    "rs": "fn {}(state: usize, event: usize) -> i32 {{",
    "ts": "function {}(state: number, event: number): number {{",
    "go": "package main\n\nfunc {}(state int, event int) int {{",
}


def source(lang, name, n, accepted, marked=False):
    bits = ", ".join(str(int(f"{a}{b}" in accepted)) for a in range(n) for b in range(n))
    table = "[...]int{" + bits + "}" if lang == "go" else "[" + bits + "]"
    code = HEADER[lang].format(name) + "\n"
    if marked:
        code += "    " + PRINT[lang].format("10 + 4 * state + event") + ";\n"
    code += f"    return {table}[state * {n} + event]"
    return code + ("\n" if lang == "py" else ";\n}\n")


def parse(text, lang, n):
    match = re.match(r"(?:package main\n\n)?(?:def|fn|func|function) ([a-z][a-z_0-9]*)\(", text)
    if not match or match[1] in ("main", "print", "println", "console"):
        raise ValueError("expected a single table function")
    bits = re.search(r"return (?:\[\.\.\.\]int\{|\[)([01](?:, [01])*)", text)
    if not bits or len(bits[1].split(", ")) != n*n:
        raise ValueError("table size differs from names")
    accepted = [f"{i//n}{i%n}" for i, b in enumerate(bits[1].split(", ")) if b == "1"]
    if source(lang, match[1], n, accepted) != text:
        raise ValueError("unsupported source")
    return match[1], accepted


def attempts(data):
    suite = json.loads(data)
    if type(suite) is not dict or set(suite) != {"states", "walks"}:
        raise ValueError("expected states and walks")
    states, walks = suite["states"], suite["walks"]
    if (type(states) is not list or not 2 <= len(states) <= 4 or
            not all(type(s) is str and re.fullmatch("[a-zA-Z0-9_]{1,48}", s) for s in states)
            or len(set(states)) != len(states)):
        raise ValueError("expected distinct state names")
    if type(walks) is not list or not walks:
        raise ValueError("expected test sequences")
    calls, tests = [], []
    for i, pair in enumerate(walks):
        if type(pair) is not list or len(pair) != 2 or not all(type(s) is str for s in pair):
            raise ValueError("expected request and response strings")
        digits, results = pair
        if (len(digits) != len(results)+1 or not results or set(results)-set("01")
                or set(digits)-set("0123"[:len(states)])):
            raise ValueError("bad state or response")
        origin = int(digits[0])
        key = f"case-{i}"
        for j, (event, ok) in enumerate(zip(digits[1:], results)):
            triple = (origin, int(event), int(ok))
            calls.append(dict(test=key, id=j, closed=True, steps=list(enumerate(triple))))
            if len(calls) > 256:
                raise ValueError("at most 256 requests")
            if ok == "1":
                origin = int(event)
        tests.append(dict(id=key, passed=True, observed=digest(results.encode()), calls=len(results)))
    return len(states), calls, tests


def run(folder, text, lang, name, calls, marked):
    commands, expected = [], []
    for call in calls:
        a, b, result = [value for _, value in call["steps"]]
        commands.append(PRINT[lang].format(f"{name}({a}, {b})") + ";")
        if marked:
            expected.append(str(10 + 4*a + b))
        expected.append(str(result))
    program = text + "\n" + WRAP[lang].format("\n".join(commands)) + "\n"
    if execute(folder, lang, program) != expected:
        raise ValueError("missing request, wrong state, or unexpected response")


def record(root, path, suite, revision):
    lang = path.split(".")[-1]
    if lang not in HEADER or not re.fullmatch("[0-9a-f]{40}(?:[0-9a-f]{24})?", revision):
        raise ValueError("unsupported language or revision")
    data = local(root, path)
    inputs = local(root, suite)
    n, calls, tests = attempts(inputs)
    name, accepted = parse(data.decode("ascii"), lang, n)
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
                if parse(text, lang, n) != (name, accepted):
                    raise ValueError("copy changed")
            marked = side == "recorded"
            if marked:
                text = source(lang, name, n, accepted, True)
            run(folder, text, lang, name, calls, marked)
            runs[side] = dict(input=identity, tests=tests, exit=0, finished=True)
    if local(root, path) != data or local(root, suite) != inputs:
        raise ValueError("inputs changed")
    return dict(format=1, path=path, suite=suite, function=name, line=3 if lang == "go" else 1,
                comparison_suite="state-requests-v1", **runs, complete=True,
                count=len(calls)*3, calls=calls)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("tests")
    args = parser.parse_args()
    rev = subprocess.check_output(["git", "rev-parse", "--verify", "HEAD"]).decode().strip()
    print(json.dumps(record(Path.cwd(), args.source, args.tests, rev)))
