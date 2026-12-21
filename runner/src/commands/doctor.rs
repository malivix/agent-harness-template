//! `doctor`: reports the toolchain, the pinned tools and the git hooks.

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
use crate::verify::run_step::{Listing, capture_output};

mod doctor_facts;
mod version_gap;
pub use doctor_facts::DoctorFacts;

const INSTALL_TOOLS: &str = "cargo xtask tools install";
/// The usage line of `doctor`.
pub(super) const USAGE: &str = "usage: cargo xtask doctor [--quiet]";
/// The folder `core.hooksPath` must name for the hooks to count as on, when
/// `[git] hooks_path` of `harness/project.toml` does not say.
#[cfg(test)]
const HOOKS_FOLDER: &str = ".githooks";
/// The hook files that folder must hold, as the `[git] hooks` default lists them.
#[cfg(test)]
const HOOK_FILES: [&str; 2] = ["pre-commit", "commit-msg"];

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
    let git = &project.git;
    let git_on = crate::vcs::is_git(root, &project);
    Ok(DoctorFacts {
        toolchain: probes(&project.doctor.probes, root)?,
        tools,
        hooks_path: if git_on {
            first_line("git", &["config", "core.hooksPath"], root)?
        } else {
            None
        },
        hooks_complete: git
            .hooks
            .iter()
            .all(|name| hook_is_usable(&root.join(&git.hooks_path).join(name))),
        hooks_folder: git.hooks_path.clone(),
        git: git_on,
        runner_pin: None,
    })
}

/// The first line of each `[doctor] probes` argv, joined by `; `. A probe that does not run
/// says `<program> not found`. `None` when no probe runs.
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
    let ran = lines.iter().any(|line| !line.ends_with(" not found"));
    Ok((ran || lines.len() > 1).then(|| lines.join("; ")))
}

/// True when the hook at `path` is a file git can run. On unix, all three execute bits are set.
fn hook_is_usable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 == 0o111
    }
    #[cfg(not(unix))]
    metadata.is_file()
}

fn tool_line(fact: &ToolFact) -> (String, bool) {
    match &fact.installed {
        Installed::Version(version) if *version == fact.pinned => {
            (format!("tool {}: {version}", fact.key), false)
        }
        Installed::Version(version) => (
            format!(
                "BLOCKER tool {} is {version}, pinned {}; fix: {INSTALL_TOOLS}",
                fact.key, fact.pinned
            ),
            true,
        ),
        Installed::Unreadable => (
            format!(
                "BLOCKER tool {} did not report a version; fix: {INSTALL_TOOLS}",
                fact.key
            ),
            true,
        ),
        Installed::Absent if fact.ci_only => {
            (format!("tool {}: not installed (ci only)", fact.key), false)
        }
        Installed::Absent if fact.scheduled_only => (
            format!("tool {}: not installed (scheduled tier only)", fact.key),
            false,
        ),
        Installed::Absent => (
            format!(
                "BLOCKER tool {} {} is missing; fix: {INSTALL_TOOLS}",
                fact.key, fact.pinned
            ),
            true,
        ),
    }
}

/// The report lines, each with true when it names a problem, and true when a line is a
/// blocker. A problem is a blocker, a runner other than the pinned version or git hooks that
/// are off.
fn entries(facts: &DoctorFacts) -> (Vec<(String, bool)>, bool) {
    let mut lines = vec![(
        format!(
            "toolchain: {}",
            facts.toolchain.as_deref().unwrap_or("rustc not found")
        ),
        false,
    )];
    lines.extend(facts.runner_pin.iter().map(|line| (line.clone(), true)));
    let mut blocked = false;
    for fact in &facts.tools {
        let (line, blocker) = tool_line(fact);
        blocked |= blocker;
        lines.push((line, blocker));
    }
    let hooks_on =
        facts.hooks_path.as_deref() == Some(facts.hooks_folder.as_str()) && facts.hooks_complete;
    lines.push(if !facts.git {
        ("git hooks: no VCS".to_owned(), false)
    } else if hooks_on {
        ("git hooks: on".to_owned(), false)
    } else {
        ("git hooks: off".to_owned(), true)
    });
    (lines, blocked)
}

/// Turns the facts into report lines and the exit code. A blocker gives exit 4.
#[must_use]
pub fn report(facts: &DoctorFacts) -> (Vec<String>, ExitCode) {
    let (entries, blocked) = entries(facts);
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
    let (entries, blocked) = entries(facts);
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
    let line = format!(
        "doctor: {}. Run cargo xtask doctor for the full report",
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
        return Ok(Report {
            lines,
            code: ExitCode::Success,
        });
    };
    if let Some(gap) = version_gap::report(&checkout, runner_pin::RUNNING) {
        let lines = if quiet_run {
            vec![gap.quiet]
        } else {
            gap.lines
        };
        return Ok(Report {
            lines,
            code: version_gap::Gap::CODE,
        });
    }
    let mut facts = collect(&repo::main_checkout()?)?;
    // A project that does not load fails only the full report; `--quiet` skips the notice.
    let project = crate::config::project::trusted::load(&checkout, None);
    // The install line is a CI command that holds the template URL, so it stays out.
    if let Ok(Err(HarnessError::Environment { what, .. })) = project
        .as_ref()
        .map(|project| runner_pin::check(project, runner_pin::RUNNING))
    {
        facts.runner_pin = Some(format!("{what}. Install that runner and check again"));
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
            if let Some(Ok(pin)) = crate::sync::ci::runner_rev(&project) {
                lines.extend(super::revision_hint(pin));
            }
        }
        let (details, code) = report(&facts);
        lines.extend(details);
        (lines, code)
    };
    Ok(Report { lines, code })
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
            hooks_path: Some(".githooks".to_owned()),
            hooks_complete: true,
            hooks_folder: ".githooks".to_owned(),
            git: true,
            runner_pin: None,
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
        facts.hooks_path = None;
        let (lines, code) = quiet(&facts);
        assert_eq!(
            lines,
            [
                "doctor: BLOCKER tool cargo-nextest 0.9.152 is missing; fix: cargo xtask tools \
              install; git hooks: off. Run cargo xtask doctor for the full report"
            ]
        );
        assert_eq!(code, ExitCode::Environment);
    }

    fn blocker_count(lines: &[String]) -> usize {
        lines.iter().filter(|l| l.starts_with("BLOCKER")).count()
    }

    #[test]
    fn missing_tool_is_blocker() {
        let mut facts = good();
        facts.tools = vec![tool("cargo-nextest", None)];
        let (lines, code) = report(&facts);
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
        assert!(lines.contains(&"tool lychee: not installed (scheduled tier only)".to_owned()));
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
    fn hooks_off_is_not_blocker() {
        let mut facts = good();
        facts.hooks_path = None;
        let (lines, code) = report(&facts);
        assert!(lines.contains(&"git hooks: off".to_owned()));
        assert_eq!(blocker_count(&lines), 0);
        assert_eq!(code, ExitCode::Success);
    }

    #[test]
    fn hooks_path_set_but_file_missing_is_off() {
        let mut facts = good();
        facts.hooks_complete = false;
        let (lines, code) = report(&facts);
        assert!(lines.contains(&"git hooks: off".to_owned()));
        assert_eq!(code, ExitCode::Success);
    }

    #[test]
    fn hooks_path_set_with_all_files_is_on() {
        let (lines, _) = report(&good());
        assert!(lines.contains(&"git hooks: on".to_owned()));
    }

    #[test]
    fn hooks_path_elsewhere_is_off() {
        let mut facts = good();
        facts.hooks_path = Some("other".to_owned());
        let (lines, _) = report(&facts);
        assert!(lines.contains(&"git hooks: off".to_owned()));
    }

    #[test]
    fn all_present_exits_zero() {
        let (lines, code) = report(&good());
        assert_eq!(code, ExitCode::Success);
        assert_eq!(lines.last().map(String::as_str), Some("doctor: ok"));
    }

    /// A git fixture whose `core.hooksPath` is `.githooks`, with a copy of the real
    /// `harness/tools.toml` and each named hook file at its mode.
    #[cfg(unix)]
    fn hooks_fixture(test_name: &str, hooks: &[(&str, u32)]) -> crate::fixture::Fixture {
        use std::os::unix::fs::PermissionsExt;
        let fixture = crate::fixture::Fixture::new(test_name);
        fixture.git_init();
        fixture.git(&["config", "core.hooksPath", HOOKS_FOLDER]);
        let tools = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/roundtrip")
            .join("harness")
            .join("tools.toml");
        fixture.write(
            "harness/tools.toml",
            &std::fs::read_to_string(tools).expect("read the real tools file"),
        );
        for (name, mode) in hooks {
            let path = format!("{HOOKS_FOLDER}/{name}");
            fixture.write(&path, "#!/bin/sh\nset -eu\nexit 0\n");
            std::fs::set_permissions(
                fixture.root().join(&path),
                std::fs::Permissions::from_mode(*mode),
            )
            .expect("set the hook mode");
        }
        fixture
    }

    #[cfg(unix)]
    fn collected_hooks_line(fixture: &crate::fixture::Fixture) -> String {
        let facts = collect(fixture.root()).expect("collect the fixture facts");
        assert_eq!(facts.hooks_path.as_deref(), Some(HOOKS_FOLDER));
        let (lines, _) = report(&facts);
        lines
            .into_iter()
            .find(|line| line.starts_with("git hooks:"))
            .expect("a git hooks line")
    }

    #[cfg(unix)]
    #[test]
    fn collect_executable_hooks_is_on() {
        let fixture = hooks_fixture(
            "doctor_collect_executable_hooks_is_on",
            &[(HOOK_FILES[0], 0o755), (HOOK_FILES[1], 0o755)],
        );
        assert_eq!(collected_hooks_line(&fixture), "git hooks: on");
    }

    #[cfg(unix)]
    #[test]
    fn collect_missing_hook_with_plain_hook_is_off() {
        let fixture = hooks_fixture(
            "doctor_collect_missing_hook_with_plain_hook_is_off",
            &[(HOOK_FILES[0], 0o644)],
        );
        assert_eq!(collected_hooks_line(&fixture), "git hooks: off");
    }

    #[cfg(unix)]
    #[test]
    fn collect_one_plain_hook_is_off() {
        let fixture = hooks_fixture(
            "doctor_collect_one_plain_hook_is_off",
            &[(HOOK_FILES[0], 0o755), (HOOK_FILES[1], 0o754)],
        );
        assert_eq!(collected_hooks_line(&fixture), "git hooks: off");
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
        assert!(lines.contains(
            &"BLOCKER tool cargo-nextest did not report a version; fix: cargo xtask tools install"
                .to_owned()
        ));
    }
}
