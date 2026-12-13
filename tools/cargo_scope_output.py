"""Compare complete Rust 1.100.0 transcripts for the two Cargo trial packages."""

import re

PASS = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
FAIL = "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out"
ROOT = ["running 1 test", "test check_shell ... ok", PASS]
MEMBER = ["running 1 test", "test check_consumer ... ok", PASS]
PANIC = [
    "running 1 test",
    "test check_consumer ... FAILED",
    "failures:",
    "---- check_consumer stdout ----",
    "thread 'check_consumer' panicked at crates/consumer/src/lib.rs:4:5:",
    "assertion `left == right` failed: shared data changed",
    'left: "bad"',
    'right: "ok"',
    "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
    "failures:",
    "check_consumer",
    FAIL,
]
LINT = [
    "error: unused variable: `trial_unused`",
    "--> crates/consumer/src/lib.rs:3:9",
    "|",
    "3 |     let trial_unused = 1;",
    "|         ^^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_trial_unused`",
    "|",
    "= note: requested on the command line with `-D unused-variables`",
    "error: could not compile `consumer` (lib test) due to 1 previous error",
]
DATA = [
    "finished",
    "ran consumer",
    "error: test failed, to rerun pass `-p consumer --lib`",
    "ran shell",
    "error: 1 target failed:",
    "`-p consumer --lib`",
]


def cargo_errors(log):
    return [
        line.strip() for line in log.splitlines() if line.strip().startswith("error")
    ]


def test_line(line):
    if line.startswith("thread "):
        match = re.fullmatch(
            r"thread 'check_consumer' [(][1-9][0-9]*[)] panicked at (.+)", line
        )
        if not match:
            raise ValueError("unexpected test panic")
        return f"thread 'check_consumer' panicked at {match[1]}"
    if line.startswith("test result:"):
        match = re.fullmatch(r"(test result: .+); finished in [0-9]+[.][0-9]+s", line)
        if not match:
            raise ValueError("incomplete test summaries")
        return match[1]
    return line


def cargo_line(line):
    if re.fullmatch(
        r"Finished `test` profile \[unoptimized \+ debuginfo\] target[(]s[)] in [0-9]+[.][0-9]+s",
        line,
    ):
        return "finished"
    target = re.fullmatch(
        r"Running unittests src/lib[.]rs [(]target/debug/"
        r"(?:deps/|build/(shell|consumer)/([a-f0-9]+)/out/)"
        r"(shell|consumer)-([a-f0-9]+)(?:[.]exe)?[)]",
        line.replace("\\", "/"),
    )
    if target and (not target[1] or target.groups()[:2] == target.groups()[2:]):
        return f"ran {target[3]}"
    raise ValueError(f"unexpected Cargo targets or diagnostics: {line}")


def transcript(log):
    """Keep stdout and stderr separate. Allow the cache to avoid compilations."""
    stdout, stderr = log.split("--- stderr ---\n")
    tests = [test_line(line.strip()) for line in stdout.splitlines() if line.strip()]
    lines = [line.strip() for line in stderr.splitlines() if line.strip()]
    compiled = set()
    while lines and lines[0].startswith("Compiling "):
        package = re.fullmatch(
            r"Compiling (shell|consumer) v0[.]1[.]0 [(].+[)]", lines.pop(0)
        )
        if not package or package[1] in compiled:
            raise ValueError("unexpected Cargo compilation")
        compiled.add(package[1])
    cargo = [
        cargo_line(line)
        if line.startswith(("Running ", "Finished ", "ran ", "finished"))
        else line
        for line in lines
    ]
    return tests, cargo, compiled


def check_pass(log, *, both):
    tests, cargo, compiled = transcript(log)
    expected = MEMBER + ROOT if both else ROOT
    targets = (
        ["finished", "ran consumer", "ran shell"] if both else ["finished", "ran shell"]
    )
    if tests != expected or cargo != targets or (not both and "consumer" in compiled):
        raise ValueError("unexpected Cargo targets or test summaries")


def detected(code, log, kind):
    if code == 0:
        check_pass(log, both=False)
        return False
    if code == 1:
        tests, cargo, compiled = transcript(log)
        if kind == "lint":
            if cargo[-1:] == [
                "warning: build failed, waiting for other jobs to finish..."
            ]:
                cargo.pop()
            if not tests and cargo == LINT and "consumer" in compiled:
                return True
        if kind == "data" and tests == PANIC + ROOT and cargo == DATA:
            return True
    raise ValueError(
        f"Expected the planted {kind} failure. Check targets and summaries"
    )


def check_control(code, log):
    if code != 0:
        raise ValueError("Expected both tests to pass")
    check_pass(log, both=True)
