# Parser samples

Each file is real tool output, recorded on 2026-11-29 for the parser tests in `xtask/src/parsers/`. The one exception is `test-flaky.xml`, which is derived from a real report, as the last section says.

## How they were recorded

- Each run used a scratch crate outside the repository, never a real crate. Each crate was its own workspace with its own `Cargo.lock`, except `nolock`.
- The toolchain was the pin, Rust 1.100.0, which gives rustfmt 1.11.0 and clippy.
- Each run had a cleared environment with only `PATH` and `HOME`. stdout and stderr went to files, so no tool saw a terminal.
- The `test` crates had the same nextest profile settings as `.config/nextest.toml` in this repository, so nextest wrote its JUnit report.
- The scratch crate folder is replaced by `/work/fixture`. The rustup folder is replaced by `/work/rustup`, and the system temp folder by `/work/tmp/`. No home folder or account name is left.

The scratch crates:

| Crate | Content |
| --- | --- |
| `pass` | `add`, with one doc test and two unit tests that pass. |
| `fail` | `add`, with a doc test and a unit test that assert `1 + 2 == 4`. |
| `none` | `add`, with no test and no doc test. |
| `broken` | A library that uses an undefined name, so it does not compile. |
| `fmtfail` | `fn bad( )  {}`, which rustfmt would change. |
| `fmtsyntax` | An unclosed parenthesis, which rustfmt cannot parse. |
| `modules` | A library with one module, so rustfmt reads two files. |
| `ignored` | `add`, whose only doc test is fenced as `ignore`. |
| `lintfail` | A needless `return` and a function with eight arguments. |
| `nolock` | No `Cargo.lock`, so `--locked` stops the run. |

## The samples

| File | Stream | Crate | Exit | Command |
| --- | --- | --- | --- | --- |
| `fmt-clean.txt` | stdout | `modules` | 0 | `cargo fmt --all --check -- -v` |
| `fmt-failing.txt` | stdout | `fmtfail` | 1 | `cargo fmt --all --check -- -v` |
| `fmt-no-test.txt` | stdout | `none` | 0 | `cargo fmt --all --check -- -v` |
| `fmt-parse-error.txt` | stderr | `fmtsyntax` | 1 | `cargo fmt --all --check -- -v` |
| `clippy-clean.json` | stdout | `pass` | 0 | `cargo clippy --locked --workspace --all-targets --message-format json -- -D warnings` |
| `clippy-failing.json` | stdout | `lintfail` | 101 | the same |
| `clippy-no-test.json` | stdout | `none` | 0 | the same |
| `clippy-locked-error.txt` | stderr | `nolock` | 101 | the same |
| `doctest-clean.txt` | stdout | `pass` | 0 | `cargo test --doc --locked` |
| `doctest-failing.txt` | stdout | `fail` | 101 | `cargo test --doc --locked` |
| `doctest-no-test.txt` | stdout | `none` | 0 | `cargo test --doc --locked` |
| `doctest-compile-error.txt` | stderr | `broken` | 101 | `cargo test --doc --locked` |
| `doctest-ignored.txt` | stdout | `ignored` | 0 | `cargo test --doc --locked` |
| `test-clean.txt` | stderr | `pass` | 0 | `cargo nextest run --locked --profile default` |
| `test-clean.xml` | JUnit report | `pass` | 0 | the same |
| `test-failing.txt` | stderr | `fail` | 100 | the same |
| `test-failing.xml` | JUnit report | `fail` | 100 | the same |
| `test-no-test.txt` | stderr | `none` | 4 | the same |
| `test-no-test.xml` | JUnit report | `none` | 4 | the same |
| `test-compile-error.txt` | stderr | `broken` | 101 | the same; nextest wrote no report |

The JUnit report is the file nextest writes at `target/nextest/default/junit.xml`. The `test-*` samples were recorded before the step gained `--retries 0 --no-tests=fail`. The default profile already sets zero retries, and 0.9.92 fails a run with no tests by default, so these flags do not change the samples.

## The derived sample

`test-flaky.xml` is `test-failing.xml` with two edits, made with `sed`:

- Each `failures="1"` became `failures="0"`.
- The `<failure type="test failure"/>` child of `tests::adds` became `<flakyFailure type="test failure"/>`.

That is the shape of a test that failed and then passed on a retry. The step runs with no retries, so no real run can produce it. The parser still reads it, as a check against a profile that turns retries on. The parser test also changes `flakyFailure` to `rerunFailure` in memory, for the same reason.

## The nextest version

The `test-*` samples were recorded with cargo-nextest 0.9.92, the only nextest on the recording machine. They were not recorded with the pin, 0.9.152 in `harness/tools.toml`. Installing the pin is an owner step. After the owner installs it, the `test-*` samples get recorded again with 0.9.152, and the parser tests run on them.

## The nextest list samples

`nextest-list-base.json` and `nextest-list-head.json` are the stdout of `cargo nextest list --locked --message-format json`, exit 0, for the `test-integrity` tests in `xtask/src/checks/test_integrity.rs`. They were recorded on 2026-11-29 with cargo-nextest 0.9.92, not the pin 0.9.152, for the reason in "The nextest version" above.

- The crate was a scratch `fixture` crate with three unit tests, `tests::adds`, `tests::adds_zero` and `tests::slow`. `tests::slow` has `#[ignore]`.
- The base sample is that crate. The head sample is the same crate after `#[cfg(any())]` went onto `tests::adds_zero`, so the head lists 2 tests and the base lists 3.
- The toolchain was the pin, Rust 1.100.0, with a cleared environment that held only `PATH` and `HOME`.
- The scratch crate folder is replaced by `/work/fixture`, and the rustup folder by `/work/rustup`. No home folder or account name is left.

## The diff-coverage samples

The `diff-coverage-*` samples are the output of `cargo llvm-cov --locked --json`, recorded on 2026-11-29 for `xtask/src/parsers/diff_coverage.rs`.

- They were recorded with cargo-llvm-cov 0.6.21, the copy on `PATH`, not the pin 0.9.2. Installing the pin is an owner step.
- The toolchain for the four crate samples was Rust 1.99.1, not the pin 1.100.0. The pin has no `llvm-tools` component on the recording machine, and installing it is a download. 1.99.1 had it.
- Each run had a cleared environment with only `PATH`, `HOME` and `CARGO_LLVM_COV_SETUP=no`, so no component was installed.
- The scratch crate folder is replaced by `/work/fixture`, and the rustup folder by `/work/rustup`.

| File | Stream | Crate | Toolchain | Exit |
| --- | --- | --- | --- | --- |
| `diff-coverage-clean.json` | stdout | `covered` | 1.99.1 | 0 |
| `diff-coverage-failing.json` | stdout | `partial` | 1.99.1 | 0 |
| `diff-coverage-no-test.json` | stdout | `none` | 1.99.1 | 0 |
| `diff-coverage-compile-error.txt` | stderr | `broken` | 1.99.1 | 1 |
| `diff-coverage-no-llvm-tools.txt` | stderr | `covered` | 1.100.0 | 1 |

`covered` tests every line of `add` and both sides of `larger`. `partial` holds the same two functions plus `unused`, which no test calls, and tests only one side of `larger`. `none` has no test. Their sources are `diff-coverage-clean-lib.rs.txt` and `diff-coverage-failing-lib.rs.txt`, so the tests can write the same lines as a change. The `.txt` ending keeps them out of the Rust file walks.

cargo-llvm-cov exits 0 when lines are not covered, so the failing sample has exit 0. The task 4 table names exit 1 for that case.
