//! `accept <milestone>`: runs every acceptance test of the milestones up to the one named
//! (roadmap, "Shared exit checks"; ADR 0022, Proposed).
//!
//! It reads `harness/milestones.toml`. A test serves a feature ID when the last `::` part of
//! its name starts with `accept_`, the ID in lower case without the dash, and `_`, as
//! `accept_t01_kills_server_that_ignores_term` serves `T-01`. It lists the tests with
//! `cargo nextest list --locked --message-format json`, the flags plan 3 read for the
//! pinned nextest. An ID with no test exits 1 before any test runs. A range with no ID runs
//! no program at all, so `accept M0` exits 0 with zero tests.

use std::path::Path;
use std::process::Command;

use super::Report;
use crate::checks::test_integrity::listing;
use crate::config::milestones::{Milestone, MilestonesFile};
use crate::exit::{ExitCode, HarnessError};
use crate::repo;

const USAGE: &str = "usage: cargo xtask accept <milestone>";

/// The tests of a milestone range.
#[derive(Debug, PartialEq, Eq)]
struct Selection {
    /// Every feature ID of the range, in file order.
    ids: Vec<String>,
    /// The full names of the tests that serve an ID, sorted.
    tests: Vec<String>,
    /// The IDs with no test, in file order.
    missing: Vec<String>,
}

/// Runs `accept` in the current checkout.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for a missing argument or an unknown milestone, and the
/// config and environment errors of the listing and the run.
pub fn run(args: &[String]) -> Result<Report, HarnessError> {
    let [milestone] = args else {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    };
    let root = repo::toplevel()?;
    let file = MilestonesFile::load(&root)?;
    accept(
        &file,
        milestone,
        || listing::running_names(&listing::nextest_list(&root, &root)?),
        |tests| run_tests(&root, tests),
    )
}

/// Selects and runs the tests of `milestone`. `list` gives the full names of every test;
/// `run_tests` runs the named tests and says whether all passed. Neither runs for a range
/// with no ID, and `run_tests` does not run when an ID has no test.
fn accept(
    file: &MilestonesFile,
    milestone: &str,
    list: impl FnOnce() -> Result<Vec<String>, HarnessError>,
    run_tests: impl FnOnce(&[String]) -> Result<bool, HarnessError>,
) -> Result<Report, HarnessError> {
    let Some(range) = file.up_to(milestone) else {
        let known: Vec<&str> = file.milestones.iter().map(|one| one.id.as_str()).collect();
        return Err(HarnessError::Usage(format!(
            "unknown milestone `{milestone}`; harness/milestones.toml lists {}",
            known.join(", ")
        )));
    };
    if range.iter().all(|one| one.accept.is_empty()) {
        return Ok(Report {
            lines: vec![format!("accept: 0 tests, {milestone}")],
            code: ExitCode::Success,
        });
    }
    let listed = list()?;
    let selection = select(range, &listed);
    if !selection.missing.is_empty() {
        let mut lines: Vec<String> = selection
            .missing
            .iter()
            .map(|id| {
                format!(
                    "accept: `{id}` of {} has no test named {}<words>",
                    home(file, id),
                    prefix(id)
                )
            })
            .collect();
        lines.push(format!(
            "accept: {} IDs without a test, {milestone}",
            selection.missing.len()
        ));
        return Ok(Report {
            lines,
            code: ExitCode::Failed,
        });
    }
    let count = tests_text(selection.tests.len());
    if run_tests(&selection.tests)? {
        Ok(Report {
            lines: vec![format!("accept: {count}, {milestone}")],
            code: ExitCode::Success,
        })
    } else {
        Ok(Report {
            lines: vec![format!("accept: {count}, {milestone}, and a test failed")],
            code: ExitCode::Failed,
        })
    }
}

/// A test count with its noun: `1 test`, else `<count> tests`.
fn tests_text(count: usize) -> String {
    if count == 1 {
        "1 test".to_owned()
    } else {
        format!("{count} tests")
    }
}

/// The milestone that lists `id`.
fn home<'a>(file: &'a MilestonesFile, id: &str) -> &'a str {
    file.milestones
        .iter()
        .find(|one| one.accept.iter().any(|known| known == id))
        .map_or("", |one| one.id.as_str())
}

/// The test-name prefix of a feature ID: `accept_`, the ID in lower case without the dash,
/// and `_`, as in `accept_t01_`.
fn prefix(id: &str) -> String {
    format!("accept_{}_", id.replace('-', "").to_lowercase())
}

/// True when the last `::` part of `test` starts with `prefix` and has words after it.
fn serves(test: &str, prefix: &str) -> bool {
    let last = test.rsplit("::").next().unwrap_or(test);
    last.strip_prefix(prefix)
        .is_some_and(|words| !words.is_empty())
}

/// The selection of `tests` for a milestone range.
fn select(range: &[Milestone], tests: &[String]) -> Selection {
    let ids: Vec<String> = range
        .iter()
        .flat_map(|one| one.accept.iter().cloned())
        .collect();
    let prefixes: Vec<String> = ids.iter().map(|id| prefix(id)).collect();
    let mut chosen: Vec<String> = tests
        .iter()
        .filter(|test| prefixes.iter().any(|prefix| serves(test, prefix)))
        .cloned()
        .collect();
    chosen.sort();
    chosen.dedup();
    let missing = ids
        .iter()
        .zip(&prefixes)
        .filter(|(_, prefix)| !tests.iter().any(|test| serves(test, prefix)))
        .map(|(id, _)| id.clone())
        .collect();
    Selection {
        ids,
        tests: chosen,
        missing,
    }
}

/// The `cargo nextest run` command of the named tests, each matched by its exact name. It
/// starts from [`listing::nextest`], so the run and the listing use one nextest and one cargo.
fn nextest_run(root: &Path, tests: &[String]) -> Result<Command, HarnessError> {
    let filter = tests
        .iter()
        .map(|test| format!("test(={test})"))
        .collect::<Vec<_>>()
        .join(" | ");
    let mut command = listing::nextest(root)?;
    command
        .args([
            "run",
            "--locked",
            "--workspace",
            "--no-tests=fail",
            "-E",
            &filter,
        ])
        .current_dir(root);
    Ok(command)
}

/// Runs the named tests and says whether all passed.
fn run_tests(root: &Path, tests: &[String]) -> Result<bool, HarnessError> {
    let status = nextest_run(root, tests)?
        .status()
        .map_err(|error| HarnessError::Environment {
            what: format!("cargo nextest did not run: {error}"),
            install: "run cargo xtask tools install to install cargo-nextest".to_owned(),
        })?;
    Ok(status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "version = 1\n[[milestone]]\nid = \"M0\"\naccept = [\"T-01\"]\n\
        [[milestone]]\nid = \"M1\"\naccept = [\"F-01\", \"W-06a\"]\n\
        [[milestone]]\nid = \"M2\"\naccept = [\"X-02\"]\n";

    fn two() -> MilestonesFile {
        MilestonesFile::parse(TWO, Path::new("harness/milestones.toml")).unwrap()
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// A listing that must not run: it fails the call that starts it.
    fn no_list() -> Result<Vec<String>, HarnessError> {
        Err(HarnessError::Usage("the listing must not run".to_owned()))
    }

    /// A test run that must not start: it fails the call that starts it.
    fn no_run(_tests: &[String]) -> Result<bool, HarnessError> {
        Err(HarnessError::Usage("no test must run".to_owned()))
    }

    #[test]
    fn m0_runs_zero_tests() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nexo");
        let file = MilestonesFile::load(&root).unwrap();
        let report = accept(&file, "M0", no_list, no_run).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(report.lines.last().unwrap(), "accept: 0 tests, M0");
    }

    #[test]
    fn missing_test_exits_one() {
        let listed = names(&["tests::accept_t01_kills_server", "tests::accept_f01"]);
        let report = accept(&two(), "M1", || Ok(listed), no_run).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            report.lines[0],
            "accept: `F-01` of M1 has no test named accept_f01_<words>"
        );
        assert_eq!(
            report.lines[1],
            "accept: `W-06a` of M1 has no test named accept_w06a_<words>"
        );
        assert_eq!(
            report.lines.last().unwrap(),
            "accept: 2 IDs without a test, M1"
        );
    }

    #[test]
    fn unknown_milestone_exits_two() {
        match accept(&two(), "M9", no_list, no_run) {
            Err(error @ HarnessError::Usage(_)) => {
                assert_eq!(error.exit_code(), ExitCode::Usage);
                assert_eq!(
                    error.to_string(),
                    "unknown milestone `M9`; harness/milestones.toml lists M0, M1, M2"
                );
            }
            other => panic!("expected a usage error, got {other:?}"),
        }
    }

    #[test]
    fn runs_earlier_milestones_too() {
        let listed = names(&[
            "core::tests::accept_w06a_denies_bad_policy",
            "tests::accept_t01_kills_server",
            "tests::accept_f01_lists_tools",
            "tests::accept_x02_counts_tokens",
            "tests::unrelated",
        ]);
        let file = two();
        let selection = select(file.up_to("M1").unwrap(), &listed);
        assert_eq!(selection.ids, ["T-01", "F-01", "W-06a"]);
        assert_eq!(
            selection.tests,
            [
                "core::tests::accept_w06a_denies_bad_policy",
                "tests::accept_f01_lists_tools",
                "tests::accept_t01_kills_server",
            ]
        );
        assert_eq!(selection.missing, Vec::<String>::new());
        let mut ran = Vec::new();
        let report = accept(
            &two(),
            "M1",
            || Ok(listed.clone()),
            |tests| {
                ran = tests.to_vec();
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(ran, selection.tests);
        assert_eq!(report.lines.last().unwrap(), "accept: 3 tests, M1");
    }

    #[test]
    fn failing_test_exits_one() {
        let listed = names(&["tests::accept_t01_kills_server"]);
        let file = MilestonesFile::parse(
            "version = 1\n[[milestone]]\nid = \"M1\"\naccept = [\"T-01\"]\n",
            Path::new("harness/milestones.toml"),
        )
        .unwrap();
        let report = accept(&file, "M1", || Ok(listed), |_| Ok(false)).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            report.lines.last().unwrap(),
            "accept: 1 test, M1, and a test failed"
        );
    }

    #[test]
    fn run_uses_listing_cargo() {
        let root = Path::new(".");
        let command = nextest_run(root, &names(&["tests::accept_t01_kills"])).unwrap();
        let listing = listing::nextest(root).unwrap();
        assert_eq!(command.get_program(), listing.get_program());
        assert_eq!(
            command.get_envs().collect::<Vec<_>>(),
            listing.get_envs().collect::<Vec<_>>()
        );
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(
            args,
            [
                "nextest",
                "run",
                "--locked",
                "--workspace",
                "--no-tests=fail",
                "-E",
                "test(=tests::accept_t01_kills)",
            ]
        );
    }

    #[test]
    fn reads_names_from_listing() {
        let listing = include_str!("../../tests/data/parsers/nextest-list-head.json");
        assert_eq!(listing::running_names(listing).unwrap(), ["tests::adds"]);
    }
}
