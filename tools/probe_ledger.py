"""Measure a focused retry and check recovery with synthetic local history.

Run python3 -B tools/probe_ledger.py after building the runner. Use --binary
to compare builds. No network, hooks or permanent project files are needed.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
from statistics import median
import tempfile
from time import monotonic

if __package__:
    from . import probe_feedback as probe
else:
    import probe_feedback as probe


def history(root, count):
    """Use a real record as the schema. Construct the chain independently."""
    probe.verify(root, "fast", "quick", "--step", "quick")
    path = root / ".harness/ledger/run.jsonl"
    record = json.loads(path.read_bytes())
    previous = "0" * 64
    with path.open("wb") as stream:
        for i in range(count):
            record.update(prev=previous, session=f"history-{i}")
            data = json.dumps(record, separators=(",", ":")).encode()
            stream.write(data + b"\n")
            previous = sha256(data).hexdigest()
    anchor = root / ".harness/state/ledger-anchor"
    anchor.write_text(json.dumps({"kinds": {"run": {"count": count, "last": previous}}}) + "\n")
    probe.check_ledger(root, count)


def trial(root, count):
    history(root, count)
    trials = []
    for _ in range(5):
        start = monotonic()
        probe.verify(root, "fast", "quick", "--step", "quick")
        trials.append(monotonic() - start)
    probe.verify(root, "full", "slow-test", "--step", "slow-test")
    probe.check_ledger(root, count + len(trials) + 2)
    folder = root / ".harness/ledger"
    with (folder / "run.jsonl").open() as stream:
        steps = [json.loads(row)["steps"] for i, row in enumerate(stream) if i >= count]
    probe.require(steps == [[["quick", "clean"]]] * len(trials) + [[["slow-test", "fail"]]],
                  "Missing or incorrect retry outcomes")
    print(f"{count} initial records, median of five retries {median(trials) * 1000:.1f} ms")

    def add(i):
        probe.run(root, "ledger", "add", "--class", "run", "--check", f"writer-{i}",
                  "--summary", "concurrent note")

    with ThreadPoolExecutor(max_workers=8) as pool:
        list(pool.map(add, range(16)))
    notes = folder / "note.jsonl"
    actual = [json.loads(line)["check"] for line in notes.read_bytes().splitlines()]
    probe.require(sorted(actual) == sorted(f"writer-{i}" for i in range(16)), "Lost a writer")
    probe.check_ledger(root, count + len(trials) + 2 + 16)
    print("All 16 concurrent notes present. The chain holds.")


def recovery(root):
    probe.verify(root, "fast", "quick")
    note = root / ".harness/ledger/note.jsonl"
    note.write_bytes(b'{"summary":"\xe2\x82')
    before = probe.run(root, "ledger", "verify", codes=(0, 1))
    probe.run(root, "ledger", "add", "--check", "after", "--class", "run", "--summary", "ok")
    after = probe.run(root, "ledger", "verify", codes=(0, 1))
    listed = probe.run(root, "ledger", "list", "--kind", "note")
    if (before.returncode == after.returncode == 1
            and "note.jsonl:1: not a ledger record" in before.stdout
            and "1 faults in 3 records" in after.stdout
            and "note:2 " in listed.stdout and " after " in listed.stdout):
        print("The runner reported the torn record and recovered the next note.")
        return 0
    print("FINDING  The runner missed the damage or lost the next note.")
    return 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("runner/target/debug/harness"))
    parser.add_argument("--records", type=int, default=20000)
    args = parser.parse_args()
    probe.runner = args.binary.resolve()
    probe.require(probe.runner.is_file() and args.records > 0, "Check the binary and record count")
    with tempfile.TemporaryDirectory(prefix="ledger-") as temp:
        base = Path(temp).resolve()
        for count in (0, args.records):
            trial(probe.fixture(base / str(count)), count)
        return recovery(probe.fixture(base / "torn"))


if __name__ == "__main__":
    raise SystemExit(main())
