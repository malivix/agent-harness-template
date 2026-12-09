//! `fails-first` (QM-213, report): new tests that never failed in a recorded run (CODE-28).
//!
//! The check reads each changed `.rs` file at the head and at the merge base and lists the
//! tests ([`inventory::tests_in`]) that the head adds. `examined` is the count of changed
//! `.rs` files. A new test is a finding unless the record of the `test-runs` hook
//! ([`test_runs::recorded_failures`]) holds a failing test whose name is its name or ends in
//! `::<name>`. The inventory names a test by its inline module path in the file, as
//! `tests::adds`, while nextest adds the module path of the file, so the match is by suffix.
//! A test that only failed to compile was never recorded, so it is a finding too. The check
//! reads only the record lines of its own checkout, so a same-named test that failed in another
//! worktree does not count. The record keeps test names without their binary, so an earlier
//! failure of a same-named test in another crate of this checkout does count.
//!
//! `examined` counts the changed `.rs` paths the check looked at, a deleted one included, so a
//! diff that only deletes Rust files reports its paths rather than an `UNKNOWN` row.
//!
//! The record lives only in the main checkout of a local machine. A CI run has none, so there
//! the check skips with a reason rather than report every new test; the review reads the
//! `Fails-first:` trailer and the test instead.
//!
//! `verify` gives no merge base on the default-branch tip, which is where the pre-commit run of
//! a branch's first commit stands. The check then compares against `HEAD`, which is that tip,
//! so the first commit is checked too. A repository with no commit skips.

use std::collections::BTreeSet;
use std::path::Path;

use crate::checks::test_integrity::inventory;
use crate::checks::{CheckContext, CheckOutput};
use crate::exit::HarnessError;
use crate::git;
use crate::hook::{clippy, test_runs};
use crate::record::Finding;
use crate::syntax::{self, Parsed};

/// The measure of a new test with no recorded failing run.
pub const QM: &str = "QM-213";

/// The reason of a CI run, which has no local record.
pub const SKIP_CI: &str = "CI has no local test-run record; review checks CODE-28";

/// The reason of a change with no `.rs` path. `when_changed` skips such a change before the
/// check runs, except with no merge base, when `verify` runs every step.
pub const SKIP_NO_RUST: &str = "no changed .rs file";

/// The reason of a run whose root has no readable checkout path to look up in the record.
pub const SKIP_NO_CHECKOUT: &str = "cannot read the checkout path that keys the test-run record";

/// The reason of a run whose checkout has no recorded failed test run. The harness ships no hook
/// that records one (ruling R-92), so a finding per new test would say nothing.
pub const SKIP_NO_RECORD: &str = "no failed test run is recorded for this checkout";

/// The reason of a run with no merge base and no `HEAD` commit.
pub const SKIP_NO_BASE: &str = "no commit to find new tests against";

/// Runs the check.
///
/// # Errors
///
/// Returns the error of git or of finding the main checkout.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    if ctx.ci {
        return Ok(skip(SKIP_CI));
    }
    let tip = git::commit_of(ctx.root, "HEAD")?;
    let Some(base) = ctx.merge_base.or(tip.as_deref()) else {
        return Ok(skip(SKIP_NO_BASE));
    };
    let main = git::main_checkout_of(ctx.root)?;
    let Some(checkout) = test_runs::checkout_key(ctx.root) else {
        return Ok(skip(SKIP_NO_CHECKOUT));
    };
    let failed = test_runs::recorded_failures(&test_runs::record_path(&main), &checkout);
    let mut output = CheckOutput::default();
    for path in ctx.changed_files {
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        output.examined = output.examined.saturating_add(1);
        let Some(head) = tests_at_head(ctx.root, path)? else {
            continue;
        };
        let text = path.to_string_lossy().replace('\\', "/");
        let before = git::show(ctx.root, base, &text)?
            .map(|text| test_names(&text, path))
            .transpose()?
            .unwrap_or_default();
        for test in head.iter().filter(|test| !before.contains(&test.name)) {
            if !was_recorded(&failed, &test.name) {
                output.findings.push(finding(ctx.root, test));
            }
        }
    }
    if output.examined == 0 {
        return Ok(skip(SKIP_NO_RUST));
    }
    if failed.is_empty() {
        return Ok(skip(SKIP_NO_RECORD));
    }
    Ok(output)
}

fn skip(reason: &str) -> CheckOutput {
    CheckOutput {
        skipped: Some(reason.to_owned()),
        ..CheckOutput::default()
    }
}

/// The tests of the file at `path` in the working tree. `None` for a deleted file or one
/// that does not parse, which other steps report.
fn tests_at_head(
    root: &Path,
    path: &Path,
) -> Result<Option<Vec<inventory::TestItem>>, HarnessError> {
    let Ok(text) = std::fs::read_to_string(root.join(path)) else {
        return Ok(None);
    };
    match syntax::parse_text(&text) {
        Parsed::File(file) => inventory::tests_in(&file, path).map(Some),
        Parsed::Broken(_) => Ok(None),
    }
}

/// The test names in `text`, the merge-base copy of `path`. A copy that does not parse has
/// none.
fn test_names(text: &str, path: &Path) -> Result<BTreeSet<String>, HarnessError> {
    match syntax::parse_text(text) {
        Parsed::File(file) => Ok(inventory::tests_in(&file, path)?
            .into_iter()
            .map(|test| test.name)
            .collect()),
        Parsed::Broken(_) => Ok(BTreeSet::new()),
    }
}

/// True when `failed` holds `name`, or a name that ends in `::<name>`.
fn was_recorded(failed: &BTreeSet<String>, name: &str) -> bool {
    let suffix = format!("::{name}");
    failed
        .iter()
        .any(|seen| seen == name || seen.ends_with(&suffix))
}

fn finding(root: &Path, test: &inventory::TestItem) -> Finding {
    let package = clippy::package_name(&root.join(&test.path), root)
        .map_or_else(String::new, |name| format!(" -p {name}"));
    Finding {
        qm: QM.to_owned(),
        path: Some(test.path.clone()),
        line: test.line,
        value: None,
        limit: None,
        message: format!("new test `{}` never failed in a recorded run", test.name),
        fix: format!(
            "break the code it covers, run `cargo nextest run --locked{package} -E \
             'test(/(^|::){}$/)'` and see it fail, then restore the code",
            test.name
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::fixture::Fixture;

    const BASE: &str = "pub fn one() -> u8 { 1 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn old_test() {\n        assert_eq!(super::one(), 1);\n    }\n}\n";

    const MANIFEST: &str = "[package]\nname = \"fx\"\nedition = \"2024\"\n";

    /// A repository whose first commit holds `src/lib.rs` as [`BASE`], then the head files
    /// `files` in the working tree. Returns the fixture and the first commit.
    fn repo(test: &str, files: &[(&str, &str)]) -> (Fixture, String) {
        let fixture = Fixture::new(test);
        fixture.git_init();
        fixture.write("Cargo.toml", MANIFEST);
        fixture.write("src/lib.rs", BASE);
        let base = fixture.commit("base");
        for (path, text) in files {
            fixture.write(path, text);
        }
        (fixture, base)
    }

    fn check(fixture: &Fixture, base: &str, changed: &[&str]) -> CheckOutput {
        check_in(fixture, Some(base), changed, Run::Local)
    }

    /// Whether a test run is local or the CI run.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Run {
        Local,
        Ci,
    }

    fn check_in(
        fixture: &Fixture,
        base: Option<&str>,
        changed: &[&str],
        run_in: Run,
    ) -> CheckOutput {
        let changed: Vec<PathBuf> = changed.iter().map(PathBuf::from).collect();
        let context = CheckContext {
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
            root: fixture.root(),
            merge_base: base,
            staged: false,
            ci: run_in == Run::Ci,
            changed_files: &changed,
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        };
        super::run(&context).unwrap()
    }

    fn record(fixture: &Fixture, failed: &[&str]) {
        let checkout = test_runs::checkout_key(fixture.root()).unwrap();
        let line = serde_json::json!({ "checkout": checkout, "failed": failed }).to_string();
        fixture.write(
            ".harness/state/failed-test-runs.jsonl",
            &format!("{line}\n"),
        );
    }

    /// Planted fault, exact form: a new `#[test]` next to an old one, with a record of another
    /// test only.
    #[test]
    fn new_test_with_no_recorded_failure_is_a_finding() {
        let head = BASE.replace(
            "    #[test]\n    fn old_test()",
            "    #[test]\n    fn new_test() {\n        assert_eq!(super::one(), 1);\n    }\n\n    #[test]\n    fn old_test()",
        );
        let (fixture, base) = repo("fails-first-exact", &[("src/lib.rs", &head)]);
        record(&fixture, &["tests::old_test"]);
        let output = check(&fixture, &base, &["src/lib.rs"]);
        assert_eq!(output.examined, 1);
        assert_eq!(output.skipped, None);
        assert_eq!(
            output.findings,
            [Finding {
                qm: QM.to_owned(),
                path: Some(PathBuf::from("src/lib.rs")),
                line: Some(6),
                value: None,
                limit: None,
                message: "new test `tests::new_test` never failed in a recorded run".to_owned(),
                fix: "break the code it covers, run `cargo nextest run --locked -p fx -E \
                      'test(/(^|::)tests::new_test$/)'` and see it fail, then restore the code"
                    .to_owned(),
            }]
        );
    }

    /// Planted fault, written another way: a `#[tokio::test]` in a new integration test file,
    /// with a record that names other tests only.
    #[test]
    fn new_path_test_in_a_new_file_is_a_finding() {
        let text = "#[tokio::test]\nasync fn adds_async() {\n    assert!(true);\n}\n";
        let (fixture, base) = repo("fails-first-other", &[("tests/it.rs", text)]);
        record(&fixture, &["tests::old_test", "adds_async_too"]);
        let output = check(&fixture, &base, &["tests/it.rs"]);
        let names: Vec<&str> = output.findings.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            names,
            ["new test `adds_async` never failed in a recorded run"]
        );
    }

    #[test]
    fn recorded_failure_clears_the_new_test() {
        let text = "#[test]\nfn adds() {\n    assert!(true);\n}\n";
        let (fixture, base) = repo("fails-first-recorded", &[("tests/it.rs", text)]);
        record(&fixture, &["adds"]);
        let output = check(&fixture, &base, &["tests/it.rs", "src/lib.rs"]);
        assert_eq!((output.examined, output.findings.len()), (2, 0));
    }

    #[test]
    fn another_checkouts_failure_does_not_clear_the_new_test() {
        let text = "#[test]\nfn adds() {\n    assert!(true);\n}\n";
        let (fixture, base) = repo("fails-first-other-checkout", &[("tests/it.rs", text)]);
        let own = test_runs::checkout_key(fixture.root()).unwrap();
        let mine = serde_json::json!({ "checkout": own, "failed": ["other"] });
        let line = serde_json::json!({ "checkout": "/elsewhere/.worktrees/b", "failed": ["adds"] });
        fixture.write(
            ".harness/state/failed-test-runs.jsonl",
            &format!("{mine}\n{line}\n"),
        );
        let output = check(&fixture, &base, &["tests/it.rs"]);
        assert_eq!((output.examined, output.findings.len()), (1, 1));
    }

    #[test]
    fn suffix_match_needs_a_path_boundary() {
        let failed: BTreeSet<String> = ["hook::tests::adds".to_owned()].into();
        assert!(was_recorded(&failed, "tests::adds"));
        assert!(was_recorded(&failed, "adds"));
        assert!(!was_recorded(&failed, "ds"));
        assert!(!was_recorded(&failed, "tests::add"));
    }

    /// Without the hook that records runs there is no evidence either way, so the check skips
    /// rather than name every new test.
    #[test]
    fn no_record_skips_with_its_reason() {
        let (fixture, base) = repo(
            "fails-first-none",
            &[("tests/it.rs", "#[test]\nfn a() {}\n")],
        );
        let output = check(&fixture, &base, &["tests/it.rs"]);
        assert_eq!(output.skipped.as_deref(), Some(SKIP_NO_RECORD));
    }

    #[test]
    fn ci_skips_with_its_reason() {
        let (fixture, base) = repo("fails-first-ci", &[("tests/it.rs", "#[test]\nfn a() {}\n")]);
        let output = check_in(&fixture, Some(&base), &["tests/it.rs"], Run::Ci);
        assert_eq!(output.skipped.as_deref(), Some(SKIP_CI));
        assert_eq!((output.examined, output.findings.len()), (0, 0));
    }

    /// On the default-branch tip `verify` gives no merge base, and the check compares
    /// against `HEAD`.
    #[test]
    fn no_merge_base_compares_against_head() {
        let text = "#[test]\nfn on_tip() {\n    assert!(true);\n}\n";
        let (fixture, _base) = repo("fails-first-tip", &[("tests/it.rs", text)]);
        record(&fixture, &["other"]);
        let output = check_in(&fixture, None, &["tests/it.rs", "src/lib.rs"], Run::Local);
        let names: Vec<&str> = output.findings.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(names, ["new test `on_tip` never failed in a recorded run"]);
        assert_eq!(output.examined, 2);
    }

    /// With no merge base `verify` runs the step whatever changed, so a change with no `.rs`
    /// path must skip, not examine nothing.
    #[test]
    fn no_rust_change_skips() {
        let (fixture, _base) = repo("fails-first-no-rust", &[("README.md", "# x\n")]);
        let output = check_in(&fixture, None, &["README.md"], Run::Local);
        assert_eq!(output.skipped.as_deref(), Some(SKIP_NO_RUST));
        assert_eq!((output.examined, output.findings.len()), (0, 0));
    }
}
