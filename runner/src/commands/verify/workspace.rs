//! `harness verify` at a multi-repo workspace root (design D-4).
//!
//! The run reads `harness/workspace.toml`, finds the repos that changed and runs each one's own
//! `verify` in process, with that repo's `harness/project.toml`, `gates.toml` and
//! `quality.toml`. It prints one section per registered repo, one more per changed linked
//! worktree of a git repo (`<repo>@<branch>`, where `harness workon <repo>` puts the agent's
//! edits), and one verdict line:
//!
//! - a git repo changed when it has a commit past its merge base with the default branch, or an
//!   uncommitted or untracked change;
//! - a repo with no git changed when files differ from the selected tier's snapshot;
//! - an unchanged main checkout prints one `SKIP` line, an unchanged worktree none;
//!   `--repo <name>` (repeatable) runs only the named repos and their worktrees, changed or
//!   not, and `--all-repos` runs every checkout;
//! - a repo whose run stops on a config or environment error is a `FAIL` section naming the
//!   error, and the other repos still run.
//!
//! The exit code is the worst of the repos. Any `FAIL` fails the workspace; a repo whose verdict
//! is advisory (no VCS) makes the verdict say so.

use std::ffi::OsString;
use std::path::Path;
use std::time::Instant;

use super::{Options, parse_options, run_lock, run_recorded};
use crate::commands::Report;
use crate::config::gates::GatesFile;
use crate::exit::{ExitCode, HarnessError};
use crate::verify::plan::Tier;
use crate::workspace::{RepoAt, Workspace};
use crate::{git, snapshot};

/// The usage of the workspace form.
const USAGE: &str = "usage: harness verify [<step>...] [--repo <name>]... [--all-repos] \
                     [other verify flags] (at a workspace root)";

/// Which repos run.
#[derive(Debug, Default, PartialEq, Eq)]
struct Selection {
    /// The `--repo` names, empty for "the changed ones".
    names: Vec<String>,
    /// `--all-repos`.
    all: bool,
}

/// Splits `--repo <name>` and `--all-repos` off the verify flags.
fn split_args(args: &[String]) -> Result<(Selection, Vec<String>), HarnessError> {
    let mut selection = Selection::default();
    let mut rest = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--repo" => match words.next() {
                Some(name) if !name.starts_with('-') => selection.names.push(name.clone()),
                Some(_) | None => {
                    return Err(HarnessError::Usage(format!(
                        "`--repo` needs a repo name\n{USAGE}"
                    )));
                }
            },
            "--all-repos" => selection.all = true,
            _ => rest.push(word.clone()),
        }
    }
    Ok((selection, rest))
}

/// What one repo's section says.
#[derive(Debug)]
struct Section {
    lines: Vec<String>,
    code: ExitCode,
    ran: bool,
    advisory: bool,
    /// The steps without a result.
    not_run: Option<String>,
}

/// Runs the workspace form at `root`.
pub(super) fn run(root: &Path, args: &[String]) -> Result<Report, HarnessError> {
    let (selection, rest) = split_args(args)?;
    let options = parse_options(&rest)?;
    if options.ci {
        return Err(HarnessError::Usage(
            "`--ci` runs in one repo's own CI; run it inside the repo, not at the workspace root"
                .to_owned(),
        ));
    }
    let workspace = Workspace::load(root)?;
    for name in &selection.names {
        if workspace.repo(name).is_none() {
            let known: Vec<String> = workspace
                .repos()
                .into_iter()
                .map(|repo| repo.name)
                .collect();
            return Err(HarnessError::Usage(format!(
                "no repo named `{name}` in harness/workspace.toml; known: {}",
                known.join(", ")
            )));
        }
    }
    let vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    let mut sections = Vec::new();
    for repo in workspace.repos() {
        let named = selection.all || selection.names.contains(&repo.name);
        if !named && !selection.names.is_empty() {
            continue;
        }
        crate::verify::cancellation::check()?;
        for checkout in checkouts(&repo) {
            crate::verify::cancellation::check()?;
            let main = checkout.dir == repo.dir;
            let wanted = named
                || changed(&checkout, options.tier).unwrap_or(true)
                // Only `verify full` moves the snapshot of the full tier.
                || options.form == super::Form::One
                    && !checkout.git
                    && (changed(&checkout, Tier::Full).unwrap_or(true)
                        || super::one::waits_for_ci(&checkout.dir, &options));
            let section = if wanted {
                run_repo(&checkout, &options, &vars)
            } else if main {
                skipped(&checkout, "unchanged")
            } else {
                continue;
            };
            crate::verify::cancellation::check()?;
            sections.push((checkout.name, section));
        }
    }
    let idle = options.names_steps() && !sections.iter().any(|(_, section)| section.ran);
    let mut report = render(&sections);
    if idle && let Some(last) = report.lines.last_mut() {
        *last = format!(
            "workspace: INCOMPLETE; not run: {} (no repo changed; add `--repo <name>`)",
            options.filter.join(", ")
        );
    }
    Ok(report)
}

/// The checkouts of `repo`: its main checkout, then each linked worktree of a git repo, named
/// `<repo>@<branch>`. A git fault lists the main checkout alone.
fn checkouts(repo: &RepoAt) -> Vec<RepoAt> {
    let mut found = vec![repo.clone()];
    if !repo.git {
        return found;
    }
    let main = crate::real_path::canonical(&repo.dir);
    let linked = crate::git::worktree::named_worktrees(&repo.dir).unwrap_or_default();
    for (branch, dir) in linked {
        if crate::real_path::canonical(&dir) != main {
            found.push(RepoAt {
                name: format!("{}@{branch}", repo.name),
                dir,
                git: true,
            });
        }
    }
    found
}

/// True when the repo has a change to check.
fn changed(repo: &RepoAt, tier: Tier) -> Result<bool, HarnessError> {
    if !repo.git {
        let selection = snapshot::change_set_for(&repo.dir, tier)?;
        return Ok(selection.recover || !selection.changed.is_empty());
    }
    let name =
        GatesFile::load(&repo.dir).map_or_else(|_| "main".to_owned(), |file| file.default_branch);
    let tips = git::Tips::read(&repo.dir, &name)?;
    if tips.head != tips.branch && tips.merge_base(&repo.dir)?.is_some() {
        return Ok(true);
    }
    Ok(!git::changed_files(&repo.dir, None, git::Changes::WorkingTree)?.is_empty())
}

fn skipped(repo: &RepoAt, why: &str) -> Section {
    Section {
        lines: vec![format!("SKIP  {} ({why})", repo.name)],
        code: ExitCode::Success,
        ran: false,
        advisory: false,
        not_run: None,
    }
}

/// Runs one repo's verify in process; an error becomes that repo's `FAIL` section.
fn run_repo(repo: &RepoAt, options: &Options, vars: &[(OsString, OsString)]) -> Section {
    // Load and validate the project only after the lock is held.
    let result = crate::own_paths::check(&repo.dir)
        .and_then(|()| run_lock::acquire(&repo.dir))
        .inspect_err(|error| {
            super::ledger_rows::record_error(&repo.dir, None, options.tier, error, vars);
        })
        .and_then(|_lock| run_recorded(&repo.dir, options, vars, Instant::now()));
    // The command names steps that another repo need not have.
    let in_repo = |line: String| {
        let Some((start, command)) = line.split_once(super::one::NO_CI) else {
            return line;
        };
        let command = command.replacen("`.", &format!("` in {}.", repo.dir.display()), 1);
        format!("{start}{}{command}", super::one::NO_CI)
    };
    match result {
        Ok(super::Outcome { report, not_run }) => Section {
            not_run,
            advisory: report
                .lines
                .last()
                .is_some_and(|line| line.contains("advisory")),
            lines: report.lines.into_iter().map(in_repo).collect(),
            code: report.code,
            ran: true,
        },
        Err(error) => Section {
            lines: vec![format!("FAIL  {}: {error}", repo.name)],
            code: worst(ExitCode::Failed, error.exit_code()),
            ran: true,
            advisory: false,
            not_run: None,
        },
    }
}

/// The worse of two exit codes: the higher number.
fn worst(left: ExitCode, right: ExitCode) -> ExitCode {
    if (right as u8) > (left as u8) {
        right
    } else {
        left
    }
}

/// The report: a heading and the lines of each section, then the verdict line.
fn render(sections: &[(String, Section)]) -> Report {
    let mut lines = Vec::new();
    let mut code = ExitCode::Success;
    let mut failed = Vec::new();
    let mut advisory = Vec::new();
    let mut incomplete = Vec::new();
    let mut ran = 0;
    for (name, section) in sections {
        lines.push(format!("== repo {name} =="));
        lines.extend(section.lines.iter().cloned());
        code = worst(code, section.code);
        if section.code != ExitCode::Success {
            failed.push(name.clone());
        }
        if section.advisory {
            advisory.push(name.clone());
        }
        if section.not_run.is_some() {
            incomplete.push(name.clone());
        }
        ran += usize::from(section.ran);
    }
    let verdict = match (failed.is_empty(), incomplete.is_empty()) {
        (false, _) => "FAIL",
        (true, false) => "INCOMPLETE",
        (true, true) => "PASS",
    };
    let mut last = format!(
        "workspace: {verdict}; {ran} of {} repos ran",
        sections.len()
    );
    if !failed.is_empty() {
        last = format!("{last}; failed: {}", failed.join(", "));
    }
    if !incomplete.is_empty() {
        last = format!("{last}; incomplete: {}", incomplete.join(", "));
    }
    if !advisory.is_empty() {
        last = format!("{last}; advisory (no VCS): {}", advisory.join(", "));
    }
    lines.push(last);
    Report { lines, code }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn repo_flags_split_off() {
        let (selection, rest) = split_args(&words(&[
            "fast", "--repo", "a", "--step", "x", "--repo", "b",
        ]))
        .unwrap();
        assert_eq!(selection.names, ["a", "b"]);
        assert!(!selection.all);
        assert_eq!(rest, ["fast", "--step", "x"]);
        let (all, _) = split_args(&words(&["fast", "--all-repos"])).unwrap();
        assert!(all.all);
        split_args(&words(&["fast", "--repo"])).unwrap_err();
        split_args(&words(&["fast", "--repo", "--staged"])).unwrap_err();
    }

    fn section(code: ExitCode, last: &str) -> Section {
        Section {
            lines: vec![last.to_owned()],
            code,
            ran: true,
            advisory: last.contains("advisory"),
            not_run: None,
        }
    }

    #[test]
    fn one_failing_repo_fails_the_workspace() {
        let report = render(&[
            ("a".to_owned(), section(ExitCode::Failed, "1 failed")),
            (
                "b".to_owned(),
                section(ExitCode::Success, "2 passed; advisory: no VCS"),
            ),
        ]);
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            report.lines,
            [
                "== repo a ==",
                "1 failed",
                "== repo b ==",
                "2 passed; advisory: no VCS",
                "workspace: FAIL; 2 of 2 repos ran; failed: a; advisory (no VCS): b"
            ]
        );
        let config = render(&[("a".to_owned(), section(ExitCode::Config, "bad"))]);
        assert_eq!(config.code, ExitCode::Config);
    }
}
