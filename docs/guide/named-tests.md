# Check a completed test run

Use this when your test can tell the runner exactly which cases it exercised. A project test runs the code. The runner reads its report, checks that the cases match the declaration and saves counts in `profile.json` under `test_runs`. These are weak signals. A complete report cannot prove that the test compares the right things.

## Choose a test before changing the code

Add an entry to `harness/declared.toml` and land it before the change you want to measure.

```toml
[[named_test]]
name = "switch"
test = "compare-switch"
producer = "suite"
version = "1.0"
check = { row = "full-small-domain", pure = true, arguments = ["bool", "bool"] }
```

All merge bases need the same declaration. Removing it in the change leaves the comparison in place. Use a distinct name per check and a stable test identifier. For the name, test, producer and version, use up to 128 ASCII letters, digits or characters from `._+-`. A leading dash and the names `.` and `..` are invalid.

## Tell the runner where to use the reports

Add an optional step to `harness/gates.toml` and pick an unused measure ID.

```toml
[[scheduled]]
id = "named-tests"
program = "harness"
args = ["adapter", "named_tests"]
parser = "facts"
report_only = true
timeout_s = 60
measure = "QM-62.named-tests"
```

Use the same ID in `harness/quality.toml`.

```toml
[[row]]
qm = "QM-62.named-tests"
step = "named-tests"
tier = "scheduled"
mode = "report"
stage = "report"
threshold = "no unexpected failures"
direction = "down"
tool = "harness"
```

Run `harness verify named-tests` to see the result or `harness verify named-tests measures` to save a profile. Ordinary verification leaves the step out.

## Write the report from a trusted test job

Use a clean checkout. In its own Git directory (`git rev-parse --absolute-git-dir`), use the folder `harness/builds`. For each check create `<row>.pending` before starting. Replace `<row>.json` atomically and remove the marker only after the whole test finished. Keep the marker if interrupted. An observed counterexample is a completed test result.

For the example above, write `full-small-domain.json` in this form. Replace the revision labels with full commit IDs. Include all best merge bases in sorted order and report comparisons in that order. Use the same producer and test identities as in the declaration. Keep the file under 8 MiB.

```json
{
  "format": 1,
  "producer": "named-tests/1",
  "head": "HEAD_ID",
  "bases": ["BASE_ID"],
  "complete": true,
  "checks": [{
    "name": "switch",
    "test": "compare-switch",
    "producer": "suite",
    "version": "1.0",
    "observed": {
      "row": "full-small-domain",
      "arguments": ["bool", "bool"],
      "vs_bases": ["===!"]
    }
  }]
}
```

### Compare a pure function

Test every tuple in declaration order, with the last argument changing fastest. Use one string per base with one character per tuple. Write `=` for equal results and `!` for a difference. Here the fourth input changed. A difference from any reference counts. To state intentional differences in advance, set `allowed` in the check to a sorted list of distinct zero-based positions.

The supported types are `unit`, `bool`, `u8`, `u16` and `enum:N` for N distinct values in a stable order. The product can have up to 1,048,576 inputs. An empty type, a text argument, an unsupported type and a larger product leave the comparison open for different reasons. The profile counts inputs, reference versions and inputs with unexpected differences.

### Compare the largest completed size

Set `check = { row = "bounded-exhaustive", candidates = [1, 2, 3] }` and use `bounded-exhaustive.json`. The list gives the number of candidate structures at each size, starting at zero. Keep the enumeration order stable. Use this observation in the same report format.

```json
{
  "row": "bounded-exhaustive",
  "current": ["+", "+-", "+~!"],
  "previous": [["+", "+-", "+~+"]]
}
```

Write one character per candidate. Use `+` for success, `!` for a counterexample, `-` for invalid and `~` for a symmetry removed by the enumerator. Include only completed sizes. An incomplete size or a run without a valid test leaves the result open. Here the third candidate at size two failed. A failure at the same position in a previous sweep is old. A size below the largest completed size at any base is a regression. The profile saves the bound, the number tested, the failures and both kinds of exclusions.
