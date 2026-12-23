//! `workon`: starts one change on a new branch in a worktree (harness.md section 4.2).
//!
//! The worktree path is the main checkout's `.worktrees/<slug>`, built from the checked branch
//! name only. The command never commits, pushes, merges or deletes a branch.

use std::path::{Path, PathBuf};

use super::Report;
use crate::branch::BranchName;
use crate::config::gates::GatesFile;
use crate::exit::{ExitCode, HarnessError};
use crate::git::{self, worktree};
use crate::repo;

mod workspace;

pub(super) const USAGE: &str =
    "usage: cargo xtask workon <type>/<name> [--from <ref>] | --list | --remove <type>/<name>";

/// What the command line asks for.
#[derive(Debug)]
enum Action {
    Create {
        branch: BranchName,
        from: Option<String>,
    },
    List,
    Remove(BranchName),
}

fn usage() -> HarnessError {
    HarnessError::Usage(USAGE.to_owned())
}

/// Parses the arguments. A `--from` value that starts with `-` is a usage error.
fn parse(args: &[String]) -> Result<Action, HarnessError> {
    match args {
        [flag] if flag == "--list" => return Ok(Action::List),
        [flag, name] if flag == "--remove" => return Ok(Action::Remove(BranchName::parse(name)?)),
        _ => {}
    }
    let mut name: Option<&String> = None;
    let mut from = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--from" {
            let value = rest.next().filter(|value| !value.starts_with('-'));
            from = Some(value.ok_or_else(usage)?.clone());
        } else if arg.starts_with('-') || name.is_some() {
            return Err(usage());
        } else {
            name = Some(arg);
        }
    }
    let branch = BranchName::parse(name.ok_or_else(usage)?)?;
    Ok(Action::Create { branch, from })
}

/// Runs the command.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    if let Some(root) = std::env::current_dir()
        .ok()
        .and_then(|here| crate::workspace::root_of(&here))
    {
        return workspace::run(&root, args);
    }
    let action = parse(args)?;
    let root = repo::main_checkout()?;
    match action {
        Action::Create { branch, from } => create(&root, &branch, from),
        Action::List => list(&root),
        Action::Remove(branch) => remove(&root, &branch),
    }
}

fn failed(line: String) -> Report {
    Report {
        lines: vec![line],
        code: ExitCode::Failed,
    }
}

fn worktree_path(root: &Path, branch: &BranchName) -> PathBuf {
    root.join(".worktrees").join(branch.slug())
}

fn default_branch(root: &Path) -> Result<String, HarnessError> {
    Ok(GatesFile::load(root)?.default_branch)
}

/// The default branch by the `gates.toml` of the branch that `origin/HEAD` names, else that
/// branch itself, so that a checked-out branch cannot name itself. The checked-out file counts
/// only when the clone knows no such branch.
fn trusted_branch(root: &Path) -> Result<String, HarnessError> {
    let Some(head) = git::origin_head(root)? else {
        return default_branch(root);
    };
    let Some(commit) = git::branch_commit(root, &head)? else {
        return default_branch(root);
    };
    let gates = git::show(root, &commit, "harness/gates.toml")?;
    let gates = gates.and_then(|text| GatesFile::from_toml(&text).ok());
    Ok(gates.map_or(head, |gates| gates.default_branch))
}

/// The start of a new branch: `from`, else `origin/<default>`, else the local default branch.
fn start_of(root: &Path, from: Option<String>) -> Result<String, HarnessError> {
    if let Some(from) = from {
        return Ok(from);
    }
    let default = trusted_branch(root)?;
    git::branch_commit(root, &default)?.ok_or_else(|| HarnessError::Environment {
        what: format!("neither origin/{default} nor {default} names a commit"),
        install: "pass --from <ref>, or create the default branch".to_owned(),
    })
}

fn create(root: &Path, branch: &BranchName, from: Option<String>) -> Result<Report, HarnessError> {
    create_at(root, branch, from, &worktree_path(root, branch))
}

/// [`create`] with the worktree at `path`.
fn create_at(
    root: &Path,
    branch: &BranchName,
    from: Option<String>,
    path: &Path,
) -> Result<Report, HarnessError> {
    let full = branch.full();
    if worktree::branch_exists(root, &full)? {
        return Ok(failed(format!(
            "workon: branch `{full}` exists already; pick another name"
        )));
    }
    if path.exists() {
        return Ok(failed(format!(
            "workon: {} exists already; pick another name",
            path.display()
        )));
    }
    let start = start_of(root, from)?;
    if let Err(text) = worktree::add(root, &full, path, &start)? {
        return Ok(failed(format!("workon: git worktree add refused: {text}")));
    }
    let mut lines = vec![format!("workon: created branch {full} from {start}")];
    lines.extend(run_setup(root, path));
    lines.push(path.display().to_string());
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}

/// How long the setup may run before `workon` stops it.
const SETUP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);

/// Runs `[workspace] workon_setup` in the new worktree at `path` (R-327). The command comes
/// from the default branch's `harness/project.toml`, never from a `--from` ref, so a branch
/// cannot pick it. It runs as a gate program does: a cleared environment without the review
/// token, the pinned `PATH`, closed stdin and a deadline. Its stdout lines come before the
/// path, so the path stays the last line; its stderr goes to the log. A setup that cannot
/// start, fails or times out gives a warning line and keeps the worktree: the setup only
/// saves time, and the worktree is ready without it.
fn run_setup(root: &Path, path: &Path) -> Vec<String> {
    let argv = match trusted_setup(root) {
        Ok(argv) => argv,
        Err(error) => return vec![format!("workon: warning: setup not run: {error}")],
    };
    let Some((program, args)) = argv.split_first() else {
        return Vec::new();
    };
    let shown = argv.join(" ");
    let warn = |why: String| vec![format!("workon: warning: setup `{shown}` {why}")];
    let parent: Vec<(std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os().collect();
    let env = match crate::verify::run_step::step_env(
        &parent,
        root,
        crate::verify::plan::Place::Local,
        &std::collections::BTreeMap::new(),
    ) {
        Ok(env) => env,
        Err(error) => return warn(format!("not run: {error}")),
    };
    if let Err(error) = crate::own_paths::check(path) {
        return warn(format!("not run: {error}"));
    }
    let logs = path.join(".artifacts").join("workon");
    if let Err(error) = std::fs::create_dir_all(&logs) {
        return warn(format!("not run: {error}"));
    }
    let run = crate::verify::run_step::run_program(&crate::verify::run_step::ProgramSpec {
        program: crate::verify::run_step::resolve_program(program, &env),
        args: args.to_vec(),
        env,
        cwd: path.to_path_buf(),
        timeout: SETUP_TIMEOUT,
        log: logs.join("setup.log"),
    });
    let mut lines: Vec<String> = String::from_utf8_lossy(&run.output.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    let log = logs.join("setup.log");
    lines.extend(if let Some(fault) = run.fault {
        warn(format!(
            "did not finish cleanly: {fault}; log: {}",
            log.display()
        ))
    } else if run.timed_out {
        warn(format!(
            "stopped after {} s; log: {}",
            SETUP_TIMEOUT.as_secs(),
            log.display()
        ))
    } else if run.output.status == Some(0) {
        vec![format!("workon: setup `{shown}` passed")]
    } else {
        warn(format!("failed; log: {}", log.display()))
    });
    lines
}

/// `[workspace] workon_setup` of the default branch's `harness/project.toml`: `origin/<default>`,
/// else the local default branch. Empty when neither holds the file.
fn trusted_setup(root: &Path) -> Result<Vec<String>, HarnessError> {
    let default = trusted_branch(root)?;
    let Some(commit) = git::branch_commit(root, &default)? else {
        return Ok(Vec::new());
    };
    let file = crate::config::project::FILE;
    match git::show(root, &commit, file)? {
        Some(text) => Ok(crate::config::project::Project::parse(
            &text,
            Path::new(&format!("{commit}:{file}")),
        )?
        .workspace
        .workon_setup),
        None => Ok(Vec::new()),
    }
}

fn list(root: &Path) -> Result<Report, HarnessError> {
    let lines = worktree::worktrees(root)?
        .into_iter()
        .map(|(branch, path)| format!("{branch} {}", path.display()))
        .collect();
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}

/// True when git lists a worktree at `path`.
fn is_listed(root: &Path, path: &Path) -> Result<bool, HarnessError> {
    let Ok(wanted) = path.canonicalize() else {
        return Ok(false);
    };
    Ok(worktree::worktrees(root)?
        .iter()
        .any(|(_, listed)| listed.canonicalize().is_ok_and(|listed| listed == wanted)))
}

fn remove(root: &Path, branch: &BranchName) -> Result<Report, HarnessError> {
    remove_at(root, branch, &worktree_path(root, branch))
}

/// [`remove`] for the worktree at `path`.
fn remove_at(root: &Path, branch: &BranchName, path: &Path) -> Result<Report, HarnessError> {
    let shown = path.display();
    if !is_listed(root, path)? {
        return Ok(failed(format!("workon: no worktree at {shown}")));
    }
    if worktree::has_changes(path)? {
        return Ok(failed(format!(
            "workon: {shown} has uncommitted changes; commit them or drop them first"
        )));
    }
    let unheld = worktree::unheld_commits(path, &default_branch(root)?)?;
    if unheld > 0 {
        return Ok(failed(format!(
            "workon: {shown} has {unheld} commit(s) that no remote and no default branch hold; \
             push the branch first"
        )));
    }
    if let Err(text) = worktree::remove(root, path)? {
        return Ok(failed(format!(
            "workon: git worktree remove refused: {text}"
        )));
    }
    Ok(Report {
        lines: vec![format!(
            "workon: removed {shown}; branch {} kept",
            branch.full()
        )],
        code: ExitCode::Success,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    fn usage_text(list: &[&str]) -> String {
        match parse(&args(list)) {
            Err(HarnessError::Usage(text)) => text,
            other => panic!("expected a usage error for {list:?}, got {other:?}"),
        }
    }

    #[test]
    fn parses_each_form() {
        match parse(&args(&["--from", "abc", "chore/x"])) {
            Ok(Action::Create { branch, from }) => {
                assert_eq!(branch.full(), "chore/x");
                assert_eq!(from.as_deref(), Some("abc"));
            }
            other => panic!("expected a create, got {other:?}"),
        }
        assert!(matches!(parse(&args(&["--list"])), Ok(Action::List)));
        match parse(&args(&["--remove", "fix/y"])) {
            Ok(Action::Remove(branch)) => assert_eq!(branch.slug(), "fix-y"),
            other => panic!("expected a remove, got {other:?}"),
        }
    }

    #[test]
    fn refuses_bad_command_lines() {
        for list in [
            &[][..],
            &["chore/x", "--from"],
            &["chore/x", "--from", "-x"],
            &["chore/x", "chore/y"],
            &["--list", "chore/x"],
            &["--force", "chore/x"],
        ] {
            assert_eq!(usage_text(list), USAGE, "for {list:?}");
        }
        assert!(usage_text(&["--remove", "Bad/x"]).contains("`Bad/x` is not a branch name"));
    }
}
