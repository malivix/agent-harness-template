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
//! - one line names the unchanged main checkouts, and none the unchanged worktrees;
//!   `--repo <name>` (repeatable) runs only the named repos and their worktrees, changed or
//!   not, and `--all-repos` runs every checkout;
//! - a repo whose run stops on a config or environment error is a failed section naming the
//!   error, and the other repos still run.
//!
//! The exit code is the worst of the repos. The last line names each failed repo with its failed
//! checks.

use std::ffi::OsString;
use std::path::Path;
use std::time::Instant;

use super::{Options, parse_options, run_lock, run_recorded};
use crate::commands::Report;
use crate::config::gates::GatesFile;
use crate::exit::{ExitCode, HarnessError};
use crate::message::{self, Ending, RunText, count, named_list, plain};
use crate::output::live;
use crate::verify::plan::Tier;
use crate::workspace::{RepoAt, Workspace};
use crate::{git, snapshot};

/// The usage of the workspace form.
const USAGE: &str = "use it like this: `harness verify [<step>...] [--repo <name>]... [--all-repos] \
                     [other verify flags]` at a workspace root";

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
                    return Err(HarnessError::Usage(message::wrong_command(
                        "`--repo` needs a repo name",
                        &[USAGE.to_owned()],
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
    /// `None` for a repo without a change, which did not run.
    text: Option<RunText>,
    code: ExitCode,
}

/// Runs the workspace form at `root`.
pub(super) fn run(root: &Path, args: &[String]) -> Result<Report, HarnessError> {
    let (selection, rest) = split_args(args)?;
    let options = parse_options(&rest)?;
    if options.ci {
        return Err(HarnessError::Usage(message::wrong_command(
            "`--ci` runs in one repo's own CI",
            &["run it inside the repo, not at the workspace root".to_owned()],
        )));
    }
    let workspace = Workspace::load(root)?;
    live::enable();
    for name in &selection.names {
        if workspace.repo(name).is_none() {
            let known: Vec<String> = workspace
                .repos()
                .into_iter()
                .map(|repo| repo.name)
                .collect();
            let fact = format!("no such repo in harness/workspace.toml: `{name}`");
            let help = format!("the known ones: {}", known.join(", "));
            return Err(HarnessError::Usage(message::wrong_command(&fact, &[help])));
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
                Section {
                    text: None,
                    code: ExitCode::Success,
                }
            } else {
                continue;
            };
            crate::verify::cancellation::check()?;
            sections.push((checkout.name, section));
        }
    }
    Ok(render(&sections, &options, &workspace))
}

/// A failed check takes priority over a missing tool in a local run. Other errors and
/// compatibility tiers retain the usual ordering.
fn workspace_code(
    sections: &[(String, Section)],
    options: &Options,
    workspace: &Workspace,
) -> ExitCode {
    if options.names_steps()
        && options.rows == super::Rows::Gate
        && sections.iter().all(|(_, section)| section.text.is_none())
        && idle_gate(workspace, &options.filter)
    {
        return ExitCode::Failed;
    }
    let failed = options.form == super::Form::One
        && sections.iter().any(|(_, section)| {
            section.code == ExitCode::Failed
                && section
                    .text
                    .as_ref()
                    .is_some_and(|text| !text.verdict.failed.is_empty())
        });
    let codes = sections.iter().filter_map(|(_, section)| {
        let missing = section.code == ExitCode::Environment
            && section
                .text
                .as_ref()
                .is_some_and(|text| text.verdict.has_missing_tools);
        (!(failed && missing)).then_some(section.code)
    });
    codes.fold(ExitCode::Success, worst)
}

/// With no run there is no plan to tell a required check from an optional report.
fn idle_gate(workspace: &Workspace, named: &[String]) -> bool {
    let mut reports = std::collections::BTreeSet::new();
    for repo in workspace.repos() {
        let Ok(file) = GatesFile::load(&repo.dir) else {
            continue;
        };
        let Ok(quality) = super::QualityFile::load(&repo.dir) else {
            continue;
        };
        for step in super::one::candidates(&file).filter(|step| named.contains(&step.id)) {
            if !crate::verify::render::only_reports(&step, &quality) {
                return true;
            }
            reports.insert(step.id);
        }
    }
    named.iter().any(|id| !reports.contains(id))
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

/// Runs one repo's verify in process; an error becomes that repo's section.
fn run_repo(repo: &RepoAt, options: &Options, vars: &[(OsString, OsString)]) -> Section {
    live::heading(&repo.name);
    // Load and validate the project only after the lock is held.
    let result = crate::own_paths::check(&repo.dir)
        .and_then(|()| run_lock::acquire(&repo.dir))
        .inspect_err(|error| {
            super::ledger_rows::record_error(&repo.dir, None, options.tier, error, vars);
        })
        .and_then(|_lock| run_recorded(&repo.dir, options, vars, Instant::now()));
    let (mut text, code) = match result {
        Ok(done) => (done.text, done.code),
        Err(error) => (
            message::stopped(&error, Some(&repo.dir)),
            worst(ExitCode::Failed, error.exit_code()),
        ),
    };
    // A command names steps that another repo need not have.
    for help in text.helps.iter_mut().chain(&mut text.after) {
        *help = format!("{help} (in {})", repo.dir.display());
    }
    live::section(&text);
    Section {
        text: Some(text),
        code,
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

/// The report: a heading and the text of each repo that ran, then the last line.
fn render(sections: &[(String, Section)], options: &Options, workspace: &Workspace) -> Report {
    let named = &options.filter;
    let mut lines = Vec::new();
    let code = workspace_code(sections, options, workspace);
    let mut unchanged = Vec::new();
    let (mut failed, mut incomplete, mut warned) = (Vec::new(), Vec::new(), Vec::new());
    for (name, section) in sections {
        let Some(text) = &section.text else {
            unchanged.push(name.as_str());
            continue;
        };
        if !live::enabled() {
            lines.push(format!("== repo {name} =="));
            lines.extend(text.lines());
            lines.push(String::new());
        }
        let verdict = &text.verdict;
        match &verdict.ending {
            Ending::DidNotRun(why) | Ending::DidNotFinish(why) => {
                failed.push(format!("{name}: did not run, {why}"));
                continue;
            }
            Ending::Judged | Ending::OnlyReported => {}
        }
        if !verdict.failed.is_empty() {
            failed.push(format!("{name}: {}", named_list(&verdict.failed)));
        } else if !verdict.not_run.is_empty() {
            incomplete.push(format!("{name}: {}", verdict.not_run.join(", ")));
        } else if !verdict.warned.is_empty() {
            warned.push(format!("{name}: {}", named_list(&verdict.warned)));
        }
    }
    let ran = sections.len() - unchanged.len();
    if !unchanged.is_empty() {
        let all = unchanged.join(", ");
        lines.push(format!(
            "note: did not run: {all} (no change in these repos)"
        ));
    }
    let of_all = format!("{ran} of {} ran", count(sections.len(), "repo"));
    let start = if code == ExitCode::Success {
        ""
    } else {
        "error: "
    };
    let last = if !failed.is_empty() {
        format!("{start}verify failed: {}; {of_all}", failed.join("; "))
    } else if ran == 0 && !named.is_empty() {
        lines.push("help: name a repo to run them there: `--repo <name>`".to_owned());
        format!(
            "{start}verify incomplete: no repo changed, so these checks did not run: {}",
            named.join(", ")
        )
    } else if !incomplete.is_empty() {
        format!(
            "{start}verify incomplete: did not run: {}; {of_all}",
            incomplete.join("; ")
        )
    } else if !warned.is_empty() {
        format!(
            "verify passed with warnings: {}; {of_all}",
            warned.join("; ")
        )
    } else {
        format!("verify passed: {of_all}")
    };
    lines.push(plain(&last));
    Report {
        messages: vec![crate::message::Message::Run {
            lines,
            sent: 0,
            annotations: Vec::new(),
        }],
        code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Verdict;

    fn sample(name: &str, sections: &[(String, Section)], args: &[&str]) -> Report {
        let fixture = crate::fixture::Fixture::new(name);
        fixture.write(
            "harness/workspace.toml",
            "[[repo]]\npath = \"a\"\n[[repo]]\npath = \"b\"\n",
        );
        fixture.write(
            "b/harness/gates.toml",
            "version = 1\n[repo]\ndefault_branch = \"main\"\n",
        );
        fixture.write(
            "a/harness/gates.toml",
            r#"version = 1
[repo]
default_branch = "main"
[[fast]]
id = "lint"
program = "sh"
parser = "exit-code"
measure = "QM-01"
[[full]]
id = "audit"
program = "sh"
parser = "exit-code"
measure = "QM-01"
report_only = true
[[fast]]
id = "generated-drift"
check = "generated-drift"
report_only = true
"#,
        );
        let quality = r#"version = 1
[[row]]
qm = "QM-96"
step = "agents-md"
tier = "fast"
mode = "gate"
stage = "report"
threshold = "0"
direction = "down"
tool = "sh"
"#;
        fixture.write("a/harness/quality.toml", quality);
        fixture.write("b/harness/quality.toml", quality);
        let workspace = Workspace::load(fixture.root()).unwrap();
        render(sections, &parse_options(&words(args)).unwrap(), &workspace)
    }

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

    fn section(verdict: Verdict, code: ExitCode) -> (String, Section) {
        let text = RunText {
            verdict,
            ..RunText::default()
        };
        let text = Some(text);
        (format!("repo{}", code as u8), Section { text, code })
    }

    #[test]
    fn the_last_line_names_each_failed_repo_with_its_checks() {
        let pair = |name: &str, what: &str| vec![(name.to_owned(), what.to_owned())];
        let failed = Verdict {
            failed: pair("lint", "2 findings"),
            ..Verdict::default()
        };
        let warned = Verdict {
            warned: pair("audit", "1 finding"),
            passed: 1,
            ..Verdict::default()
        };
        let idle = Section {
            text: None,
            code: ExitCode::Success,
        };
        let broken = Verdict::did_not_run("harness/gates.toml is not valid");
        let report = sample(
            "workspace_failed",
            &[
                section(failed, ExitCode::Failed),
                section(warned, ExitCode::Success),
                section(broken, ExitCode::Config),
                ("idle".to_owned(), idle),
            ],
            &[],
        );
        assert_eq!(report.code, ExitCode::Config);
        assert_eq!(
            report.lines(),
            [
                "== repo repo1 ==",
                "error: verify failed: lint (2 findings); 0 checks passed in 0.0 s",
                "",
                "== repo repo0 ==",
                "warning: findings that do not block: audit (1 finding)",
                "verify passed with warnings: audit (1 finding); 1 check in 0.0 s",
                "",
                "== repo repo3 ==",
                "error: verify did not run: harness/gates.toml is not valid",
                "",
                "note: did not run: idle (no change in these repos)",
                "error: verify failed: repo1: lint (2 findings); repo3: did not run, \
                 harness/gates.toml is not valid; 3 of 4 repos ran"
            ]
        );
    }

    #[test]
    fn a_named_check_that_no_repo_ran_is_no_pass() {
        let idle = || Section {
            text: None,
            code: ExitCode::Success,
        };
        let report = sample("workspace_idle", &[("a".to_owned(), idle())], &["lint"]);
        assert_eq!(
            report.lines().last().unwrap(),
            "error: verify incomplete: no repo changed, so these checks did not run: lint"
        );
        assert_eq!(report.code, ExitCode::Failed);
        // Repo A only reports it, but B has the ordinary required built-in.
        let mixed = sample(
            "workspace_idle",
            &[("a".to_owned(), idle()), ("b".to_owned(), idle())],
            &["generated-drift"],
        );
        assert_eq!(mixed.code, ExitCode::Failed);
        for args in [
            &["lint", "--report-only"][..],
            &["fast", "--step", "lint"],
            &["audit"],
            &["mutants"],
            &["agents-md"],
        ] {
            let optional = sample("workspace_idle", &[("a".to_owned(), idle())], args);
            assert_eq!(optional.code, ExitCode::Success, "{args:?}");
            assert!(
                optional
                    .lines()
                    .last()
                    .unwrap()
                    .starts_with("verify incomplete")
            );
        }
    }

    #[test]
    fn a_failed_check_takes_precedence_over_a_missing_tool_in_another_repo() {
        let missing = || {
            section(
                Verdict {
                    has_missing_tools: true,
                    not_run: words(&["lint"]),
                    ..Verdict::default()
                },
                ExitCode::Environment,
            )
        };
        let failed = section(
            Verdict {
                failed: vec![("test".to_owned(), "1 finding".to_owned())],
                ..Verdict::default()
            },
            ExitCode::Failed,
        );
        let alone = sample("workspace_missing_tool", &[missing()], &[]);
        assert_eq!(alone.code, ExitCode::Environment);
        assert!(
            alone
                .lines()
                .last()
                .unwrap()
                .starts_with("error: verify incomplete")
        );
        let mixed = [failed, missing()];
        let both = sample("workspace_missing_tool", &mixed, &[]);
        assert_eq!(both.code, ExitCode::Failed);
        assert_eq!(
            sample("workspace_missing_tool", &mixed, &["fast"]).code,
            ExitCode::Environment
        );
    }
}
