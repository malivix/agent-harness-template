//! `doctor`: reports the toolchain, the pinned tools and a tracked git hooks folder in use.

use std::path::Path;
use std::process::Command;

use super::tools_install::only_scheduled;
use super::verify::runner_pin;
use super::{Report, tool_probe};
use crate::config::gates::GatesFile;
use crate::config::project::Project;
use crate::config::tools::{Installed, ToolsFile};
use crate::exit::{ExitCode, HarnessError};
use crate::repo;
use crate::scaffold::migrations::version_key;
use crate::verify::run_step::{Listing, capture_output};

mod doctor_facts;
mod version_gap;
pub use doctor_facts::DoctorFacts;

const INSTALL_TOOLS: &str = "cargo xtask tools install";
/// The usage line of `doctor`.
pub(super) const USAGE: &str = "usage: cargo xtask doctor [--quiet]";

/// What `doctor` found for one pinned tool.
#[derive(Debug)]
pub struct ToolFact {
    /// The tool name.
    pub key: String,
    /// The pinned version.
    pub pinned: String,
    /// The version installed under the main checkout's `.harness/tools`, when there is one.
    pub installed: Installed,
    /// True when the tool runs in CI only, so a missing copy is no blocker.
    pub ci_only: bool,
    /// True when only the scheduled tier runs the tool, so a missing copy is no blocker.
    pub scheduled_only: bool,
}

/// The first line of a program's stdout, when it runs and succeeds.
fn first_line(program: &str, args: &[&str], folder: &Path) -> Result<Option<String>, HarnessError> {
    let mut command = Command::new(program);
    command
        .env_remove("GH_TOKEN")
        .args(args)
        .current_dir(folder);
    let deadline = tool_probe::setup_deadline(None);
    let result = capture_output(&mut command, Some(deadline)).map_err(|error| {
        HarnessError::Environment {
            what: format!("doctor probe `{program}` failed: {error}"),
            install: "check the command time and output size".to_owned(),
        }
    })?;
    let line = match result {
        Listing::Output(output) if output.status == Some(0) => {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .next()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
        }
        Listing::Output(_) | Listing::StartError(_) => None,
    };
    deadline.check()?;
    Ok(line)
}

/// Reads the facts from the machine. No tool is installed or changed.
///
/// # Errors
///
/// Returns a [`HarnessError`] when `harness/tools.toml` is bad or an installed tool cannot run.
pub fn collect(root: &Path) -> Result<DoctorFacts, HarnessError> {
    let project = Project::load(root)?;
    // A project with no `harness/tools.toml` pins no tool.
    let file = if root.join("harness").join("tools.toml").is_file() {
        Some(ToolsFile::load(root)?)
    } else {
        None
    };
    let gates = GatesFile::load(root).ok();
    let mut tools = Vec::new();
    for tool in file.iter().flat_map(ToolsFile::tools) {
        tools.push(ToolFact {
            key: tool.key.clone(),
            pinned: tool.version.clone(),
            installed: tool_probe::installed(root, tool, gates.as_ref(), None)?,
            ci_only: tool.ci_only,
            scheduled_only: gates
                .as_ref()
                .is_some_and(|gates| only_scheduled(gates, &tool.key)),
        });
    }
    Ok(DoctorFacts {
        toolchain: probes(&project.doctor.probes, root)?,
        tools,
        tracked_hooks: tracked_hooks(root, &project)?,
        unused_settings: crate::config::project::unused::of(root),
        runner_pin: None,
        plain_worktree: None,
    })
}

/// The scope and the value of `core.hooksPath` when it names a tracked folder of the checkout.
pub(super) fn tracked_hooks(
    root: &Path,
    project: &Project,
) -> Result<Option<(String, String)>, HarnessError> {
    if !crate::vcs::is_git(root, project) {
        return Ok(None);
    }
    let args = ["config", "--show-scope", "--type=path", "core.hooksPath"];
    let line = first_line("git", &args, root)?;
    let Some((scope, value)) = line.as_deref().and_then(|line| line.split_once('\t')) else {
        return Ok(None);
    };
    // A branch can name another folder in its own settings, so the folder of the trusted
    // copy and the usual one count too. Git tracks nothing in the folder of a hook manager
    // that writes its own copies, such as `.husky/_`.
    let trusted = crate::config::project::trusted::load(root, None).ok();
    let mut folders = vec![".githooks", &project.git.hooks_path];
    folders.extend(trusted.as_ref().map(|copy| copy.git.hooks_path.as_str()));
    let known = folders
        .iter()
        .any(|folder| names_folder(root, value, folder));
    let tracked = known || crate::git::tracks(root, value)?;
    Ok(tracked.then(|| (scope.to_owned(), value.to_owned())))
}

/// The command that turns the Git hooks of `core.hooksPath` off in `scope`.
pub(super) fn unset_hooks(scope: &str) -> String {
    let place = match scope {
        "global" | "system" | "worktree" => format!("--{scope} "),
        _ => String::new(),
    };
    format!("git config {place}--unset core.hooksPath")
}

/// The first line of each `[doctor] probes` argv, joined by `; `. A probe that does not run
/// says `<program> not found`. `None` without probes.
fn probes(probes: &[Vec<String>], root: &Path) -> Result<Option<String>, HarnessError> {
    let mut lines = Vec::new();
    for argv in probes {
        if let Some((program, args)) = argv.split_first() {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            lines.push(
                first_line(program, &args, root)?.unwrap_or_else(|| format!("{program} not found")),
            );
        }
    }
    Ok((!lines.is_empty()).then(|| lines.join("; ")))
}

/// True when the `core.hooksPath` value names `folder` of the checkout at `root`, by a relative
/// or an absolute path. The folder may be missing here: a branch can bring it.
fn names_folder(root: &Path, value: &str, folder: &str) -> bool {
    let (named, wanted) = (root.join(value), root.join(folder));
    let real = crate::real_path::canonical;
    let below_root = |base: &Path| named == base.join(folder) && real(base) == real(root);
    real(&named) == real(&wanted) || named.ancestors().any(below_root)
}

fn tool_line(fact: &ToolFact) -> (String, bool) {
    match &fact.installed {
        Installed::Version(version) if *version == fact.pinned => {
            (format!("tool {}: {version}", fact.key), false)
        }
        Installed::Version(version) => (
            format!("{} is {version}, pinned {}", fact.key, fact.pinned),
            true,
        ),
        Installed::Unreadable => (format!("{} did not report a version", fact.key), true),
        Installed::Absent if fact.ci_only => {
            (format!("tool {}: not installed (ci only)", fact.key), false)
        }
        Installed::Absent if fact.scheduled_only => (
            format!("tool {}: not installed (scheduled checks only)", fact.key),
            false,
        ),
        Installed::Absent => (format!("{} {} is missing", fact.key, fact.pinned), true),
    }
}

#[derive(Clone, Copy)]
enum Detail {
    Full,
    Quiet,
}

/// The report lines, each with true when it names a problem, and true when a line is a
/// blocker. A problem is a blocker, a runner other than the pinned version, git hooks in a
/// tracked folder or a plain Git worktree of a jj repository.
fn entries(facts: &DoctorFacts, detail: Detail) -> (Vec<(String, bool)>, bool) {
    let mut lines = Vec::new();
    lines.extend(
        facts
            .toolchain
            .iter()
            .map(|found| (format!("toolchain: {found}"), false)),
    );
    if !facts.unused_settings.is_empty() {
        let names = facts.unused_settings.join(", ");
        let line = format!("harness/project.toml: nothing reads {names}; remove them");
        lines.push((line, false));
    }
    let notices = facts.plain_worktree.iter().chain(&facts.runner_pin);
    lines.extend(notices.map(|line| (line.clone(), true)));
    let mut blocked = false;
    for fact in &facts.tools {
        let (line, blocker) = tool_line(fact);
        blocked |= blocker;
        if blocker && matches!(detail, Detail::Full) {
            lines.push((format!("error[doctor]: {line}"), true));
            lines.push((format!("  = help: run `{INSTALL_TOOLS}`"), false));
        } else {
            lines.push((line, blocker));
        }
    }
    lines.extend(facts.tracked_hooks.iter().map(|(scope, folder)| {
        let line = format!(
            "git hooks: core.hooksPath is {folder}, a folder of the checkout, so a branch you \
             check out can run programs; the owner runs: {}",
            unset_hooks(scope)
        );
        (line, true)
    }));
    (lines, blocked)
}

/// Turns the facts into report lines and the exit code. A blocker gives exit 4.
#[must_use]
pub fn report(facts: &DoctorFacts) -> (Vec<String>, ExitCode) {
    let (entries, blocked) = entries(facts, Detail::Full);
    let mut lines: Vec<String> = entries.into_iter().map(|(line, _)| line).collect();
    if blocked {
        lines.push("doctor: blocked".to_owned());
        (lines, ExitCode::Environment)
    } else {
        lines.push("doctor: ok".to_owned());
        (lines, ExitCode::Success)
    }
}

/// The `--quiet` report for the session start hook (owner decision 2026-11-30): no line when
/// nothing is wrong, else one line that names each problem. The exit code is the one of
/// [`report`].
#[must_use]
pub fn quiet(facts: &DoctorFacts) -> (Vec<String>, ExitCode) {
    let (entries, blocked) = entries(facts, Detail::Quiet);
    let problems: Vec<String> = entries
        .into_iter()
        .filter(|(_, problem)| *problem)
        .map(|(line, _)| line)
        .collect();
    let code = if blocked {
        ExitCode::Environment
    } else {
        ExitCode::Success
    };
    if problems.is_empty() {
        return (Vec::new(), code);
    }
    let help = if blocked {
        format!(". Run `{INSTALL_TOOLS}`")
    } else {
        String::new()
    };
    let line = format!(
        "doctor: {}{help}. Run cargo xtask doctor for the full report",
        problems.join("; ")
    );
    (vec![line], code)
}

/// The report of a folder with no project, such as right after the runner is installed.
fn no_project(folder: &Path) -> Result<Vec<String>, HarnessError> {
    let git = first_line("git", &["--version"], folder)?;
    Ok(vec![
        format!("runner: {}", env!("CARGO_PKG_VERSION")),
        git.unwrap_or_else(|| "git: not found; a project with no VCS needs none".to_owned()),
        "doctor: ok; no harness project here. Next: run `harness init` in a project folder, \
         then `harness doctor` again"
            .to_owned(),
    ])
}

/// True when the pin of `project` is old, not this runner: an upgrade to this runner's version
/// leaves the pin to the project. A newer pin waits for its upgrade, so that runner is right.
fn has_old_pin(root: &Path, project: &Project) -> bool {
    is_pin_older(project)
        && locked_version(root).is_some_and(|version| version == runner_pin::RUNNING)
}

/// True when `project` pins a version below this runner's. No pin is no older one.
fn is_pin_older(project: &Project) -> bool {
    let pinned = project.project.runner_version.as_deref();
    let pinned = pinned.unwrap_or_default().trim().trim_start_matches('v');
    !pinned.is_empty() && version_key(pinned) < version_key(runner_pin::RUNNING)
}

/// The line for the trusted commit `pin` when it is not this build. An upgraded project that pins
/// no version does not tell which of the two is old, so its line names both ways. It gets none
/// when the files at `root` pin this build already: that pin counts from the merge on.
fn revision_line(root: &Path, project: &Project, pin: &str) -> Option<String> {
    let line = super::revision_hint(pin)?;
    let version = project.project.runner_version.as_deref();
    let is_unpinned = version.unwrap_or_default().trim().is_empty();
    let is_upgraded = locked_version(root).is_some_and(|locked| locked == runner_pin::RUNNING);
    if !is_unpinned || !is_upgraded {
        return Some(line);
    }
    let here = Project::load(root).ok();
    if here.is_some_and(|branch| branch.harness.runner_rev.trim() == super::BUILD) {
        return None;
    }
    Some(format!(
        "{line}. If the pin is the older one, set runner_rev and runner_version to this runner \
         instead"
    ))
}

/// The template version that the files at `root` come from.
fn locked_version(root: &Path) -> Option<String> {
    let lock = crate::scaffold::lock::Lock::load(root).ok()??;
    Some(lock.template_version)
}

/// The request for the pinned runner in place of this one, which `what` names. Before an upgrade
/// this runner can be the new one that the upgrade needs, so the line names that way too.
fn other_runner_line(root: &Path, project: &Project, what: &str) -> String {
    let is_before_upgrade = is_pin_older(project)
        && locked_version(root)
            .is_some_and(|version| version_key(&version) < version_key(runner_pin::RUNNING));
    let upgrade = if is_before_upgrade {
        ". To upgrade the project instead, run harness upgrade --check"
    } else {
        ""
    };
    format!("{what}. Install that runner and check again{upgrade}")
}

/// The request for a new pin in place of the old one, which `what` names. Nothing when the files
/// at `root` pin this runner already: that pin counts from the merge on.
fn new_pin_line(root: &Path, what: &str) -> Option<String> {
    let here = Project::load(root).ok()?.project.runner_version;
    if here.is_some_and(|pin| pin.trim().trim_start_matches('v') == runner_pin::RUNNING) {
        return None;
    }
    Some(format!(
        "{what}. The project is upgraded to {}, so change the pin as harness upgrade --check says",
        runner_pin::RUNNING
    ))
}

/// Runs the command for the main checkout. `--quiet` prints the [`quiet`] report.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let quiet_run = match args {
        [] => false,
        [flag] if flag == "--quiet" => true,
        _ => {
            return Err(HarnessError::Usage(USAGE.to_owned()));
        }
    };
    let here = std::env::current_dir().unwrap_or_default();
    let Some(checkout) = repo::harness_root(&here) else {
        let lines = if quiet_run {
            Vec::new()
        } else {
            no_project(&here)?
        };
        return Ok(Report::text(lines, ExitCode::Success));
    };
    if let Some(gap) = version_gap::report(&checkout, runner_pin::RUNNING) {
        let lines = if quiet_run {
            vec![gap.quiet]
        } else {
            gap.lines
        };
        return Ok(Report::text(lines, version_gap::Gap::CODE));
    }
    let mut facts = collect(&repo::main_checkout()?)?;
    facts.plain_worktree = crate::jj::warning(&checkout);
    // The settings are the ones of this folder, which can be a worktree with an edit.
    facts.unused_settings = crate::config::project::unused::of(&checkout);
    // A project that does not load fails only the full report; `--quiet` skips the notice.
    let project = crate::config::project::trusted::load(&checkout, None);
    let old_pin = project
        .as_ref()
        .is_ok_and(|project| has_old_pin(&checkout, project));
    if let Ok(project) = &project
        && let Some(what) = runner_pin::warning(project, runner_pin::RUNNING)
    {
        facts.runner_pin = if old_pin {
            new_pin_line(&checkout, &what)
        } else {
            Some(other_runner_line(&checkout, project, &what))
        };
    }
    let (lines, code) = if quiet_run {
        quiet(&facts)
    } else {
        let project = project?;
        let mut lines = Vec::new();
        if !project.harness.template_repo.trim().is_empty() {
            lines.push(
                "CI: verify worker read access to the template. For a private repository, \
                use a read-only mirror. Local checks cannot confirm CI access."
                    .to_owned(),
            );
            if !old_pin && let Some(Ok(pin)) = crate::sync::ci::runner_rev(&project) {
                lines.extend(revision_line(&checkout, &project, pin));
            }
        }
        let (details, code) = report(&facts);
        lines.extend(details);
        (lines, code)
    };
    Ok(Report::text(lines, code))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(key: &str, installed: Option<&str>) -> ToolFact {
        ToolFact {
            key: key.to_owned(),
            pinned: "0.9.152".to_owned(),
            installed: installed.map_or(Installed::Absent, |v| Installed::Version(v.to_owned())),
            ci_only: false,
            scheduled_only: false,
        }
    }

    fn good() -> DoctorFacts {
        DoctorFacts {
            toolchain: Some("rustc 1.100.0".to_owned()),
            tools: vec![tool("cargo-nextest", Some("0.9.152"))],
            tracked_hooks: None,
            unused_settings: Vec::new(),
            runner_pin: None,
            plain_worktree: None,
        }
    }

    #[test]
    fn a_setting_that_nothing_reads_is_named() {
        let mut facts = good();
        facts.unused_settings = vec!["paths.keep_runs", "docs.plans"];
        let (lines, code) = report(&facts);
        let wanted = "harness/project.toml: nothing reads paths.keep_runs, docs.plans; remove them";
        assert!(lines.iter().any(|line| line == wanted), "{lines:?}");
        assert_eq!(code, ExitCode::Success);
    }

    #[test]
    fn a_project_without_probes_reports_no_toolchain() {
        let root = std::env::temp_dir();
        let mut facts = good();
        facts.toolchain = probes(&[], &root).unwrap();
        let (lines, _) = report(&facts);
        assert!(
            !lines.iter().any(|line| line.contains("toolchain")),
            "{lines:?}"
        );
        let missing = vec!["no-such-program".to_owned(), "--version".to_owned()];
        facts.toolchain = probes(&[missing], &root).unwrap();
        let (named, _) = report(&facts);
        assert_eq!(named[0], "toolchain: no-such-program not found");
    }

    /// Nothing tells which one is old when an upgraded project pins a commit and no version.
    #[test]
    fn a_commit_pin_without_a_version_gets_both_ways() {
        let fixture = crate::fixture::Fixture::new("doctor_commit_pin");
        let set = |version: &str, rev: &str, locked: &str| {
            let text = format!(
                "[project]\nrunner_version = \"{version}\"\n[harness]\nrunner_rev = \"{rev}\"\n"
            );
            fixture.write("harness/project.toml", &text);
            let lock = format!("version = 1\ntemplate_version = \"{locked}\"\npacks = []\n");
            fixture.write("harness/harness.lock", &lock);
            Project::load(fixture.root()).unwrap()
        };
        let old = "b".repeat(64);
        let line = |trusted: &Project| revision_line(fixture.root(), trusted, &old);
        let both = "set runner_rev and runner_version";
        let trusted = set("", &old, runner_pin::RUNNING);
        let said = line(&trusted).unwrap();
        assert!(said.contains(&old) && said.contains(both), "{said}");
        // The branch pins this build already: that counts from the merge on.
        set(
            runner_pin::RUNNING,
            super::super::BUILD,
            runner_pin::RUNNING,
        );
        assert_eq!(line(&trusted), None);
        for (version, locked) in [("", "0.0.1"), (runner_pin::RUNNING, runner_pin::RUNNING)] {
            let project = set(version, &old, locked);
            let plain = line(&project).unwrap();
            assert!(plain.contains(&old) && !plain.contains(both), "{plain}");
        }
    }

    #[test]
    fn quiet_healthy_report_prints_nothing() {
        let (lines, code) = quiet(&good());
        assert_eq!(lines, Vec::<String>::new());
        assert_eq!(code, ExitCode::Success);
    }

    #[test]
    fn quiet_report_names_each_problem_on_one_line() {
        let mut facts = good();
        facts.tools = vec![tool("cargo-nextest", None)];
        facts.tracked_hooks = Some(("local".to_owned(), ".githooks".to_owned()));
        let (lines, code) = quiet(&facts);
        assert_eq!(
            lines,
            [
                "doctor: cargo-nextest 0.9.152 is missing; git hooks: core.hooksPath is .githooks, a folder of the checkout, so a \
              branch you check out can run programs; the owner runs: git config --unset \
              core.hooksPath. Run `cargo xtask tools install`. Run cargo xtask doctor for the full report"
            ]
        );
        assert_eq!(code, ExitCode::Environment);
    }

    fn blocker_count(lines: &[String]) -> usize {
        lines
            .iter()
            .filter(|l| l.starts_with("error[doctor]:"))
            .count()
    }

    #[test]
    fn missing_tool_is_blocker() {
        let mut facts = good();
        facts.tools = vec![tool("cargo-nextest", None)];
        let (lines, code) = report(&facts);
        crate::message::tests::assert_golden(
            "doctor",
            &crate::message::tests::golden(&lines, code),
        );
        assert_eq!(blocker_count(&lines), 1);
        assert!(
            lines
                .iter()
                .any(|l| l.contains("cargo xtask tools install"))
        );
        assert_eq!(code, ExitCode::Environment);
    }

    /// `verify fast` and `full` run without a tool that only the scheduled tier names.
    #[test]
    fn a_missing_scheduled_tool_is_not_blocker() {
        let mut facts = good();
        facts.tools = vec![ToolFact {
            scheduled_only: true,
            ..tool("lychee", None)
        }];
        let (lines, code) = report(&facts);
        assert_eq!(blocker_count(&lines), 0, "{lines:?}");
        assert_eq!(code, ExitCode::Success);
        assert!(lines.contains(&"tool lychee: not installed (scheduled checks only)".to_owned()));
    }

    #[test]
    fn wrong_version_is_blocker() {
        let mut facts = good();
        facts.tools = vec![tool("cargo-nextest", Some("0.9.100"))];
        let (lines, code) = report(&facts);
        assert_eq!(blocker_count(&lines), 1);
        assert_eq!(code, ExitCode::Environment);
    }

    #[test]
    fn all_present_exits_zero() {
        let (lines, code) = report(&good());
        assert_eq!(code, ExitCode::Success);
        assert_eq!(lines.last().map(String::as_str), Some("doctor: ok"));
    }

    /// Git runs the hooks of a tracked folder from the branch it checks out. Doctor names that
    /// setting, however it is written, and says nothing of any other.
    #[test]
    fn a_hooks_path_in_the_checkout_is_a_problem() {
        let fixture = crate::fixture::Fixture::new("doctor_hooks_path_in_the_checkout");
        fixture.git_init();
        let absolute = fixture.root().join(".githooks").display().to_string();
        let real = crate::real_path::canonical(fixture.root()).join(".githooks/");
        let hooks_line = || {
            let (lines, code) = report(&collect(fixture.root()).unwrap());
            assert_eq!(code, ExitCode::Success);
            let mut found = lines.into_iter().filter(|line| line.contains("hooks:"));
            let line = found.next();
            assert_eq!(found.next(), None);
            line
        };
        assert_eq!(hooks_line(), None);
        for value in [
            ".githooks",
            ".githooks/",
            "./.githooks",
            &absolute,
            &real.to_string_lossy(),
        ] {
            fixture.git(&["config", "core.hooksPath", value]);
            assert_eq!(
                hooks_line(),
                Some(format!(
                    "git hooks: core.hooksPath is {value}, a folder of the checkout, so a branch \
                     you check out can run programs; the owner runs: git config --unset \
                     core.hooksPath"
                ))
            );
        }
        for value in [".husky/_", ".git/hooks", "/opt/hooks", "/opt/.githooks"] {
            fixture.git(&["config", "core.hooksPath", value]);
            assert_eq!(hooks_line(), None, "{value}");
        }
        fixture.write(".husky/post-checkout", "#!/bin/sh\n");
        fixture.git(&["config", "core.hooksPath", ".husky"]);
        assert_eq!(hooks_line(), None, "not tracked");
        fixture.git(&["add", ".husky"]);
        assert!(hooks_line().is_some(), "tracked");
        fixture.write(
            "harness/project.toml",
            "version = 1\n[git]\nhooks_path = \"tools/hooks/\"\nhooks = [\"pre-commit\"]\n",
        );
        fixture.git(&["config", "core.hooksPath", "tools/hooks"]);
        assert!(hooks_line().is_some());
        // The folder exists on some branches only.
        std::fs::create_dir_all(fixture.root().join("tools/hooks")).unwrap();
        assert!(hooks_line().is_some());
    }

    /// The command that removes the setting names the file that holds it.
    #[test]
    fn the_hooks_line_names_the_scope_of_the_setting() {
        for (scope, command) in [
            ("local", "git config --unset core.hooksPath"),
            ("global", "git config --global --unset core.hooksPath"),
        ] {
            let mut facts = good();
            facts.tracked_hooks = Some((scope.to_owned(), ".githooks".to_owned()));
            let (lines, _) = report(&facts);
            assert!(
                lines.iter().any(|line| line.ends_with(command)),
                "{lines:?}"
            );
        }
    }

    /// The look at the tracked files runs no program that the Git settings name.
    #[cfg(unix)]
    #[test]
    fn the_hooks_check_starts_no_file_monitor() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = crate::fixture::Fixture::new("doctor_file_monitor");
        fixture.git_init();
        fixture.write("monitor.sh", "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n");
        let monitor = fixture.root().join("monitor.sh");
        std::fs::set_permissions(&monitor, PermissionsExt::from_mode(0o755)).unwrap();
        fixture.commit("base");
        fixture.git(&["config", "core.fsmonitor", &monitor.to_string_lossy()]);
        fixture.git(&["config", "core.hooksPath", "/etc"]);
        assert_eq!(collect(fixture.root()).unwrap().tracked_hooks, None);
        assert!(!fixture.root().join("ran").exists());
    }

    /// A branch can name another folder in its own settings. Doctor still knows the folder of
    /// the default branch and the usual one.
    #[test]
    fn a_branch_cannot_hide_the_hooks_path() {
        let fixture = crate::fixture::Fixture::new("doctor_hidden_hooks_path");
        fixture.git_init();
        let file = |folder: &str| {
            let text = format!("version = 1\n[git]\nhooks_path = \"{folder}\"\n");
            fixture.write("harness/project.toml", &text);
        };
        file("tools/hooks");
        fixture.commit("base");
        fixture.branch("feat/x");
        file("elsewhere");
        fixture.commit("hide");
        let found = || collect(fixture.root()).unwrap().tracked_hooks;
        for value in ["tools/hooks", "elsewhere", ".githooks"] {
            fixture.git(&["config", "core.hooksPath", value]);
            assert!(found().is_some(), "{value}");
        }
        fixture.git(&["config", "core.hooksPath", "other"]);
        assert_eq!(found(), None);
    }

    #[test]
    fn ci_only_tool_missing_is_not_blocker() {
        let mut facts = good();
        facts.tools = vec![ToolFact {
            ci_only: true,
            ..tool("cargo-nextest", None)
        }];
        let (_, code) = report(&facts);
        assert_eq!(code, ExitCode::Success);
    }

    #[test]
    fn unreadable_version_is_blocker() {
        let mut facts = good();
        facts.tools = vec![ToolFact {
            installed: Installed::Unreadable,
            ..tool("cargo-nextest", None)
        }];
        let (lines, code) = report(&facts);
        assert_eq!(code, ExitCode::Environment);
        assert!(
            lines.contains(&"error[doctor]: cargo-nextest did not report a version".to_owned())
        );
    }
}
