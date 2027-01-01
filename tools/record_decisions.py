"""Record Boolean examples on an exact, small, side-effect-free function."""
import argparse
import json
import platform
import re
import subprocess
import tempfile
from pathlib import Path

from record_paths import PRINT, TOOLS, WRAP, digest, execute, local

HEADER = {
    "py": "def {}({}):",
    "rs": "fn {}({}) -> i32 {{",
    "go": "package main\n\nfunc {}({}) int {{",
    "ts": "function {}({}): number {{",
}
PARAM = {"py": "", "rs": ": bool", "go": " bool", "ts": ": boolean"}
BODY = {
    "py": "\n    if {}:\n        return 1\n    return 0\n",
    "rs": "\n    if {} {{ return 1; }}\n    return 0;\n}}\n",
    "go": "\n    if {} {{ return 1 }}\n    return 0\n}}\n",
    "ts": "\n    if ({}) {{ return 1; }}\n    return 0;\n}}\n",
}
MARK = {
    "py": 'def marked(i, x):\n    print(i + ("T" if x else "F"))\n    return x\n',
    "rs": 'fn marked(i: &str, x: bool) -> bool {\n    println!("{}{}", i, if x { "T" } else { "F" });\n    x\n}\n',
    "go": 'func marked(i string, x bool) bool {\n    if x { println(i + "T") } else { println(i + "F") }\n    return x\n}\n',
    "ts": 'function marked(i: string, x: boolean): boolean {\n    console.log(i + (x ? "T" : "F"));\n    return x;\n}\n',
}


def source(lang, name, params, names, ops, marked=False):
    terms = [f'marked("{i}", {x})' if marked else x for i, x in enumerate(names)]
    signs = {"&": " and ", "|": " or "} if lang == "py" else {"&": " && ", "|": " || "}
    expr = terms[0] + "".join(signs[op] + term for op, term in zip(ops, terms[1:]))
    args = ", ".join(x + PARAM[lang] for x in params)
    return HEADER[lang].format(name, args) + BODY[lang].format(expr)


def parse(text, lang):
    # Compare every source byte with the supported spelling before execution.
    start = re.match(r"(?:package main\n\n)?(?:def|fn|func|function) ([a-z][a-z_0-9]*)\(([^)]*)\)", text)
    if not start or start[1] in ("marked", "main", "print", "println", "console"):
        raise ValueError("expected a single named function")
    params = "".join(re.findall(r"(?:^|, )([a-d])", start[2]))
    if params not in ("ab", "abc", "abcd"):
        raise ValueError("expected two to four Boolean parameters")
    line = text[start.end():].splitlines()
    if len(line) < 2:
        raise ValueError("missing decision")
    expr = line[1].split("{")[0].removeprefix("    if ").strip(" ():").split()
    if len(expr) not in (3, 5, 7) or not all(len(x) == 1 and x in params for x in expr[::2]):
        raise ValueError("expected only Boolean operands")
    names = "".join(expr[::2])
    ops = "".join({"and": "&", "&&": "&", "or": "|", "||": "|"}.get(x, "") for x in expr[1::2])
    if len(ops) + 1 != len(names) or source(lang, start[1], params, names, ops) != text:
        raise ValueError("unsupported decision")
    return start[1], params, names, ops


def examples(data, params):
    pairs = json.loads(data)
    if type(pairs) is not list or not 1 <= len(pairs) <= 256:
        raise ValueError("expected 1 to 256 test cases")
    for pair in pairs:
        if type(pair) is not list or len(pair) != 2:
            raise ValueError("expected an input and result")
        bits, result = pair
        if (type(bits) is not str or len(bits) != len(params) or set(bits) - set("01")
                or type(result) is not int or result not in (0, 1)):
            raise ValueError("expected one bit per parameter and a 0 or 1 answer")
    return pairs


def observations(lines, pairs, ops, names):
    # Each marker comes from exactly one evaluated operand. Check its
    # position against the preceding marker before numbering its edge.
    at = 0
    calls = []
    for case, (bits, expected) in enumerate(pairs):
        edges = [0]
        i = 0
        while i < len(names):
            value = bits[ord(names[i]) - ord("a")] == "1"
            if lines[at:at+1] != [str(i) + ("T" if value else "F")]:
                raise ValueError("missing, repeated or inconsistent evaluation")
            at += 1
            first_true = i == len(ops) or ops[i] == "&"
            edges.append(1 + 2*i + int(value != first_true))
            if value and first_true:
                i += 1
            elif value:
                break
            else:
                split = ops.find("|", i)
                if split < 0:
                    break
                i = split + 1
        if lines[at:at+1] != [str(expected)] or int(value) != expected:
            raise ValueError("unexpected decision outcome")
        at += 1
        edges.append(1 + 2*len(names) + int(not value))
        calls.append(dict(test=f"case-{case}", id=0, steps=list(enumerate(edges)), closed=True))
    if at != len(lines):
        raise ValueError("extra test output")
    return calls


def program(text, lang, name, pairs):
    values = ("False", "True") if lang == "py" else ("false", "true")
    tests = []
    for bits, _ in pairs:
        args = ", ".join(values[int(c)] for c in bits)
        tests.append(PRINT[lang].format(f"{name}({args})") + ";")
    return text + "\n" + WRAP[lang].format("\n".join(tests)) + "\n"


def record(root, path, suite, revision):
    lang = path.split(".")[-1]
    if lang not in HEADER or not re.fullmatch("[0-9a-f]{40}(?:[0-9a-f]{24})?", revision):
        raise ValueError("unsupported language or revision")
    data = local(root, path)
    inputs = local(root, suite)
    text = data.decode("ascii")
    name, params, names, ops = parse(text, lang)
    pairs = examples(inputs, params)
    build = digest(Path(__file__).read_bytes() + Path(__file__).with_name("record_paths.py").read_bytes()
                   + json.dumps(TOOLS[lang]).encode())
    identity = dict(source=digest(data), suite=digest(inputs), revision=revision, build=build,
                    target=platform.system() + "-" + platform.machine())
    runs = {}
    for side in ("original", "copy", "recorded"):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            if side != "original":
                original = folder / "source"
                original.write_bytes(data)
                text = original.read_text(encoding="ascii")
                if parse(text, lang) != (name, params, names, ops):
                    raise ValueError("copy changed")
            if side == "recorded":
                text = source(lang, name, params, names, ops, marked=True) + MARK[lang]
            lines = execute(folder, lang, program(text, lang, name, pairs))
            if side == "recorded":
                calls = observations(lines, pairs, ops, names)
                lines = [line for line in lines if line in ("0", "1")]
            if lines != [str(result) for _, result in pairs]:
                raise ValueError("wrong or missing result")
            tests = [dict(id=f"case-{i}", passed=True, observed=digest(line.encode()), calls=1)
                     for i, line in enumerate(lines)]
            runs[side] = dict(input=identity, tests=tests, exit=0, finished=True)
    if runs["original"] != runs["copy"] or runs["copy"] != runs["recorded"]:
        raise ValueError("outcome changed")
    if local(root, path) != data or local(root, suite) != inputs:
        raise ValueError("inputs changed")
    return dict(format=1, path=path, suite=suite, function=name, line=3 if lang == "go" else 1,
                comparison_suite="boolean-pairs-v1", **runs, complete=True,
                count=sum(len(c["steps"]) for c in calls), calls=calls)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("tests")
    args = parser.parse_args()
    rev = subprocess.check_output(["git", "rev-parse", "--verify", "HEAD"]).decode().strip()
    print(json.dumps(record(Path.cwd(), args.source, args.tests, rev)))
