"""Record both exits of one isolated integer decision in disposable test programs."""
import argparse
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
import tempfile
from pathlib import Path

NAME = r"([a-zA-Z_][a-zA-Z_0-9]*)"
NUMBER = r"-?(?:0|[1-9][0-9]{0,9})"
TEST = rf"\2[ \t]*(?:<=|>=|===?|!==?|<|>)[ \t]*{NUMBER}"
RET = rf"(return[ \t]+{NUMBER};?)"
BODY = rf"\s*{{\s*if\s*\(?{TEST}\)?\s*{{\s*{RET}\s*}}\s*{RET}\s*}}"
SHAPES = {
    "py": rf"def {NAME}\({NAME}\):\n    if {TEST}:\n        {RET}\n    {RET}",
    "rs": rf"fn {NAME}\({NAME}:\s*i32\)\s*->\s*i32{BODY}",
    "go": rf"package main\n\s*func {NAME}\({NAME} int\) int{BODY}",
    "ts": rf"function {NAME}\({NAME}:\s*number\)\s*:\s*number{BODY}",
}
TOOLS = {
    "py": [sys.executable, "-I", "-B"],
    "ts": ["pnpm", "exec", "node"],
    "go": ["go", "run"],
    "rs": ["rustc", "--edition=2024"],
}
PRINT = {"py": "print({})", "ts": "console.log({})", "go": "println({})",
         "rs": 'println!("{{}}", {})'}
WRAP = {"py": "{}", "ts": "{}", "rs": "fn main() {{\n{}\n}}", "go": "func main() {{\n{}\n}}"}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def local(root, path):
    if not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_./-]*", path):
        raise ValueError("use a project-relative path")
    here = root
    for part in path.split("/"):
        here = here / part
        if part in ("", ".", "..") or here.is_symlink():
            raise ValueError("expected a local file without links")
    if not here.is_file() or here.stat().st_size > 65536:
        raise ValueError("missing or oversized input")
    return here.read_bytes()


def suite_of(data):
    cases = json.loads(data)
    if type(cases) is not list or not 1 <= len(cases) <= 256:
        raise ValueError("expected 1 to 256 test pairs")
    for pair in cases:
        if type(pair) is not list or len(pair) != 2 or not all(
            type(n) is int and -(2**31) <= n < 2**31 for n in pair
        ):
            raise ValueError("expected pairs of signed 32-bit integers")
    return cases


def program(source, lang, cases, match, recording):
    # These are the only exits. Print at the return, leaving the decision intact.
    if recording:
        for index in (1, 0):
            pos = match.start(index + 3)
            marker = PRINT[lang].format(f'"p{index}"')
            source = source[:pos] + marker + "; " + source[pos:]
    function = match[1]
    tests = [PRINT[lang].format(f"{function}({arg})") + ";" for arg, _ in cases]
    return source + "\n" + WRAP[lang].format("\n".join(tests)) + "\n"


def execute(folder, lang, text):
    name = "main." + lang
    (folder / name).write_text(text)
    env = {k: v for k, v in os.environ.items() if k in (
        "PATH", "HOME", "TMPDIR", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME",
        "XDG_STATE_HOME", "GIT_CONFIG_GLOBAL", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "GOCACHE"
    )}
    env.update(GOWORK="off", GOENV="off", GO111MODULE="off", GOPROXY="off",
               GOTOOLCHAIN="local", GOTELEMETRY="off", npm_config_offline="true")
    if lang == "ts":
        (folder / "package.json").write_text("{}\n")
    command = TOOLS[lang] + [name]
    if lang == "rs":
        subprocess.run(command, cwd=folder, env=env, check=True, capture_output=True)
        command = ["./main"]
    run = subprocess.run(command, cwd=folder, env=env, check=True, capture_output=True)
    stream, other = (run.stderr, run.stdout) if lang == "go" else (run.stdout, run.stderr)
    if other:
        raise ValueError("unexpected test output")
    return stream.decode("ascii").splitlines()


def observe(lines, cases, recording):
    width = 2 if recording else 1
    if len(lines) != width * len(cases):
        raise ValueError("incomplete test output")
    tests, calls = [], []
    for i, (_, expected) in enumerate(cases):
        result = lines[width * (i + 1) - 1]
        if result != str(expected):
            raise ValueError(f"case {i} failed")
        key = f"case-{i}"
        tests.append(dict(id=key, passed=True, observed=digest(result.encode()), calls=1))
        if recording:
            # The graph of this shape always has one entry and two return blocks.
            marker = lines[2 * i]
            if marker not in ("p0", "p1"):
                raise ValueError("missing exit")
            edges = (0, 1, 3) if marker == "p0" else (0, 2, 4)
            calls.append(dict(test=key, id=0, steps=list(enumerate(edges)), closed=True))
    return tests, calls


def record(root, path, suite, revision):
    data = local(root, path)
    inputs = local(root, suite)
    cases = suite_of(inputs)
    lang = path.split(".")[-1]
    text = data.decode("ascii")
    if lang not in SHAPES or not re.fullmatch("[0-9a-f]{40}(?:[0-9a-f]{24})?", revision):
        raise ValueError("unknown language or revision")
    match = re.fullmatch(SHAPES[lang] + r"\s*", text, flags=re.ASCII)
    if not match:
        raise ValueError("expected one integer decision with two literal returns")
    line = text.count("\n", 0, match.start(1)) + 1
    target = platform.system() + "-" + platform.machine()
    build = digest(Path(__file__).read_bytes() + json.dumps(TOOLS[lang]).encode())
    identity = dict(source=digest(data), suite=digest(inputs), revision=revision,
                    build=build, target=target)
    runs = {}
    for side in ("original", "copy", "recorded"):
        recording = side == "recorded"
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            if side != "original":
                copy = folder / "source"
                copy.write_bytes(data)
                text = copy.read_bytes().decode("ascii")
            code = program(text, lang, cases, match, recording)
            tests, calls = observe(execute(folder, lang, code), cases, recording)
            runs[side] = dict(input=identity, tests=tests, exit=0, finished=True)
    if not runs["original"] == runs["copy"] == runs["recorded"]:
        raise ValueError("outcome changed")
    if local(root, path) != data or local(root, suite) != inputs:
        raise ValueError("inputs changed")
    return dict(format=1, path=path, suite=suite, function=match[1], line=line,
                **runs, complete=True, count=sum(len(c["steps"]) for c in calls), calls=calls)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("tests")
    args = parser.parse_args()
    revision = subprocess.check_output(["git", "rev-parse", "--verify", "HEAD"]).decode().strip()
    print(json.dumps(record(Path.cwd(), args.source, args.tests, revision)))


if __name__ == "__main__":
    main()
