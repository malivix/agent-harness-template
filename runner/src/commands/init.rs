//! `harness init`: installs the harness into the current folder (design D-2, D-3, D-5).
//!
//! It copies `template/` so each template-owned file is byte-identical, picks the packs (the
//! named ones, else the detected ones; `core` always, last), merges them into
//! `harness/gates.toml`, `quality.toml` and `tools.toml`, writes `harness/project.toml` from the
//! template text with the answers set, installs the pack files, runs `harness sync`, and
//! writes `harness/harness.lock`. It installs no git hook and never changes the git config.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use super::Report;
use crate::config::project::Owner;
use crate::exit::{ExitCode, HarnessError};
use crate::pack::merge::{Application, Merged, is_new, merge_for};
use crate::pack::render::Unit;
use crate::pack::{self, Pack};
use crate::scaffold::adopt::{self, ProjectFile};
use crate::scaffold::detect::{self, Asked, Choice};
use crate::scaffold::files;
use crate::scaffold::install::install_all;
use crate::scaffold::lock::{Class, Entry, Lock};
use crate::scaffold::project_file::{self, Settings};
use crate::scaffold::source::{self, Source};
use crate::scaffold::unfinished;

pub(super) const USAGE: &str = "usage: harness init [--packs <a,b>] [--layout folder|repo|monorepo|multi-repo] \
                     [--vcs git|none] [--name <name>] [--owner <login>] [--from <dir>] [--yes]";

/// The project file path.
const PROJECT: &str = "harness/project.toml";

/// Whether a person or an agent runs the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// A person at a terminal.
    Person,
    /// An agent, or no terminal.
    Agent,
}

/// The command-line answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// `--from`.
    pub from: Option<PathBuf>,
    /// `--packs`.
    pub packs: Option<Vec<String>>,
    /// `--layout`.
    pub layout: Option<String>,
    /// `--vcs`.
    pub vcs: Option<String>,
    /// `--name`.
    pub name: Option<String>,
    /// `--owner`.
    pub owner: Option<String>,
    /// `--yes`: no question first.
    pub yes: bool,
}

fn parse(args: &[String]) -> Result<Options, HarnessError> {
    let mut options = Options::default();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if flag == "--yes" {
            options.yes = true;
            continue;
        }
        let value = rest
            .next()
            .cloned()
            .ok_or_else(|| HarnessError::Usage(format!("`{flag}` needs a value\n{USAGE}")))?;
        match flag.as_str() {
            "--from" => options.from = Some(PathBuf::from(value)),
            "--packs" => {
                options.packs = Some(
                    value
                        .split(',')
                        .map(|name| name.trim().to_owned())
                        .collect(),
                );
            }
            "--layout" => options.layout = Some(value),
            "--vcs" => options.vcs = Some(value),
            "--name" => options.name = Some(value),
            "--owner" => options.owner = Some(value),
            _ => {
                return Err(HarnessError::Usage(format!(
                    "unknown flag `{flag}`\n{USAGE}"
                )));
            }
        }
    }
    Ok(options)
}

/// A person runs the command when stdin is a terminal and no agent variable is set
/// ([`crate::agent::session`]).
#[must_use]
pub fn who() -> Who {
    let agent = crate::agent::session(&crate::agent::process_vars());
    if std::io::stdin().is_terminal() && !agent {
        Who::Person
    } else {
        Who::Agent
    }
}

/// Runs `init` in the current folder.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let options = parse(args)?;
    let root = std::env::current_dir().map_err(|error| HarnessError::Environment {
        what: format!("cannot read the current folder: {error}"),
        install: "run init from the project folder".to_owned(),
    })?;
    crate::user_settings::check(&root)?;
    if who() == Who::Person && !options.yes {
        let question = format!("Install the harness into {}? [y/N]", root.display());
        if !crate::output::ask(&question).unwrap_or(false) {
            return Ok(Report {
                lines: vec!["init: stopped; nothing was written".to_owned()],
                code: ExitCode::Success,
            });
        }
    }
    run_in(&root, &options)
}

/// Installs the harness into `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for a bad answer or a folder that already has a lock,
/// [`HarnessError::Config`] for a pack or project file problem, and
/// [`HarnessError::Environment`] when a file cannot be written or git fails.
/// Returns [`HarnessError::PendingCopy`] if an existing proposal cannot be reused.
pub fn run_in(root: &Path, options: &Options) -> Result<Report, HarnessError> {
    crate::user_settings::check(root)?;
    if root.join(crate::scaffold::lock::FILE).is_file() {
        return Err(HarnessError::Usage(
            "this folder already has harness/harness.lock; run `harness upgrade --from <dir>`"
                .to_owned(),
        ));
    }
    crate::sync::check_existing(root).map_err(before_writing)?;
    let source = source::resolve(options.from.as_deref())?;
    let settings_base = answers(root, options)?;
    let all: Vec<Pack> = pack::names(&source.packs())
        .iter()
        .map(|name| pack::load(&source.packs(), name))
        .collect::<Result<_, _>>()?;
    let mut choice = choose(root, &all, options)?;
    if settings_base.layout == "multi-repo" {
        // Each repo keeps its own harness and packs; the root holds the workspace files.
        choice.units.clear();
        if options.packs.is_none() {
            choice.root.clear();
        }
    }
    let mut settings = settings_base;
    settings.runner_version.clone_from(&source.version);
    (settings.template_repo, settings.runner_rev) = source.origin();
    settings.packs = choice
        .root
        .iter()
        .cloned()
        .chain(["core".to_owned()])
        .collect();
    if settings.layout.is_empty() {
        settings.layout = default_layout(&settings.vcs, &choice);
    }
    settings.units.clone_from(&choice.units);
    let environment = environment(root, &choice);
    settings.workon_setup = environment.argv;
    let apps = applications(root, &all, &choice, &settings.name)?;
    // init writes `[harness] crate_dir = ""`: the project installs the runner, so it has no
    // harness crate (ruling R-18).
    let merged = merge_for(&apps, &settings.default_branch, "")?;
    let mut lock = Lock {
        version: 1,
        template_version: source.version.clone(),
        packs: used_names(&apps),
        files: Vec::new(),
    };
    let (project_file, text) = project_text(root, &source, &settings, &merged)?;
    check_paths(root, &source, &lock.packs, &text).map_err(before_writing)?;
    let mut lines = Vec::new();
    let whose = unfinished::begin(root, project_file)?;
    match project_file {
        ProjectFile::New => crate::sync::write_inside(root, PROJECT, &text)?,
        ProjectFile::Kept => lines.push(format!("init: kept the project's {PROJECT}")),
    }
    let map = crate::config::read(&source.template().join("AGENTS.md"))?;
    lines.extend(adopt::agents_file(root, &map, whose)?);
    lines.extend(adopt::own_rules(root)?);
    lines.extend(install_files(root, &source, &mut lock)?);
    lines.extend(write_seeds(root, &merged, &mut lock)?);
    if settings.layout == "multi-repo" {
        lines.push(write_workspace(root, &all)?);
    }
    lines.extend(sync_and_lock(root, &mut lock)?);
    unfinished::end(root)?;
    lines.extend(budget_line(
        &merged,
        crate::config::project::Project::load(root)?.fast_deadline_s(),
    )?);
    lines.push(format!(
        "init: {} files installed; packs {}; layout {}; vcs {}",
        lock.files.len(),
        lock.packs.join(", "),
        settings.layout,
        settings.vcs
    ));
    lines.extend(ci_runner_line(&settings));
    lines.extend(environment.due);
    lines.extend(tools_lines(root, &settings.vcs).map_err(|error| after_install(root, error))?);
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}

/// The command that installs the dependencies of the chosen units, and in `due` the line that
/// names it while they are missing.
fn environment(root: &Path, choice: &Choice) -> crate::environment::Found {
    let at_root = choice.root.iter().map(|pack| (".", pack.as_str()));
    let in_units = choice.units.iter().flat_map(|unit| {
        let packs = unit.packs.iter();
        packs.map(|pack| (unit.path.as_str(), pack.as_str()))
    });
    let mut found = crate::environment::of_units(root, at_root.chain(in_units));
    found.due = found
        .due
        .map(|command| format!("init: environment not installed; next: {command}"));
    found
}

/// The lock is in place. A second init would fail before the probe.
fn after_install(root: &Path, error: HarnessError) -> HarnessError {
    match error {
        HarnessError::Environment { what, install } => {
            let runner = project_runner(root);
            HarnessError::Environment {
                what: format!("files installed but tool check failed\n{what}"),
                install: format!(
                    "{install}\nthen run `{runner} tools install` and `{runner} doctor`"
                ),
            }
        }
        other @ (HarnessError::Config { .. }
        | HarnessError::PendingCopy(_)
        | HarnessError::Unmet(_)
        | HarnessError::Usage(_)) => other,
    }
}

fn project_runner(root: &Path) -> String {
    crate::config::project::Project::load(root)
        .map_or_else(|_| "harness".to_owned(), |project| project.project.runner)
}

/// `error` of a file of the project's, with the step that follows its fix.
fn before_writing(error: HarnessError) -> HarnessError {
    match error {
        HarnessError::Config {
            path,
            line,
            message,
        } => HarnessError::Config {
            path,
            line,
            message: format!(
                "{message}. init wrote nothing; once the file is right, run `harness init` again"
            ),
        },
        HarnessError::Environment { what, install } => HarnessError::Environment {
            what: format!("{what}. init wrote nothing"),
            install: format!("{install}, then run `harness init` again"),
        },
        other
        @ (HarnessError::Usage(_) | HarnessError::PendingCopy(_) | HarnessError::Unmet(_)) => other,
    }
}

/// The warning of a merged fast tier whose `timeout_s` values sum past the deadline (ruling
/// R-19). `init` does not refuse it: `verify` keeps the deadline on the steps it plans, which
/// in a monorepo are the changed units only.
fn budget_line(
    merged: &crate::pack::merge::Merged,
    deadline: u32,
) -> Result<Option<String>, HarnessError> {
    use crate::config::gates::GatesFile;
    let total = GatesFile::from_toml(&merged.gates)?.fast_budget();
    Ok((total > deadline).then(|| {
        format!(
            "init: warning: the fast steps' timeout_s values sum to {total} s, over the \
             {deadline} s deadline of harness verify; a run that plans them all may FAIL \
             with timeouts. Lower timeout_s in harness/gates.toml, or move steps to the full tier"
        )
    }))
}

/// The warning of a git project whose CI has no template commit to install the runner from.
fn ci_runner_line(settings: &Settings) -> Option<String> {
    if settings.vcs != "git" || !settings.runner_rev.is_empty() {
        return None;
    }
    Some(
        "init: warning: CI cannot install this template's runner yet, since the template folder is not a \
         clone of an https:// repo at a pushed commit. Set template_repo and runner_rev (the \
         full commit ID) under [harness] in harness/project.toml, then run harness sync"
            .to_owned(),
    )
}

/// Offer the shorter setup if it saves work. Keep the complete command last (R-16).
fn tools_lines(root: &Path, vcs: &str) -> Result<Vec<String>, HarnessError> {
    use crate::config::tools::ToolsFile;
    if !root.join("harness").join("tools.toml").is_file() {
        return Ok(Vec::new());
    }
    let file = ToolsFile::load(root)?;
    let tools_root = if vcs == "git" && crate::git::is_checkout_root(root)? {
        crate::git::main_checkout_of(root).unwrap_or_else(|_| root.to_path_buf())
    } else {
        root.to_path_buf()
    };
    let gates = crate::config::gates::GatesFile::load(root).ok();
    let mut quick = false;
    let mut missing = Vec::new();
    for tool in file.tools() {
        let later = gates
            .as_ref()
            .is_some_and(|gates| super::tools_install::only_scheduled(gates, &tool.key));
        // An absent scheduled program can be costly. Do not execute it during init.
        let absent = if later {
            !crate::config::tools::binary_path(&tools_root, &tool.key).is_file()
        } else {
            !super::tools_install::trusted_for(&tools_root, tool, gates.as_ref(), None)?
        };
        if absent {
            quick |= gates.as_ref().is_some_and(|gates| {
                super::tools_install::outside_tier(
                    gates,
                    crate::verify::plan::Tier::Fast,
                    &tool.key,
                )
            });
            if !later {
                missing.push(format!("{} {}", tool.key, tool.version));
            }
        }
    }
    if missing.is_empty() {
        return Ok(Vec::new());
    }
    let runner = project_runner(root);
    let mut lines = Vec::new();
    if quick {
        lines.push(format!(
            "init: For the first fast check, run {runner} tools install --tier fast."
        ));
    }
    lines.push(format!(
        "init: {} pinned tools are not installed ({}); next: {runner} tools install",
        missing.len(),
        missing.join(", ")
    ));
    Ok(lines)
}

/// The answers that do not depend on the packs.
fn answers(root: &Path, options: &Options) -> Result<Settings, HarnessError> {
    let vcs = options.vcs.clone().unwrap_or_else(|| {
        if present(&root.join(".git")) {
            "git"
        } else {
            "none"
        }
        .to_owned()
    });
    if !matches!(vcs.as_str(), "git" | "none") {
        return Err(HarnessError::Usage(format!(
            "`--vcs {vcs}`: give git or none\n{USAGE}"
        )));
    }
    let layout = options.layout.clone().unwrap_or_default();
    if !matches!(
        layout.as_str(),
        "" | "folder" | "repo" | "monorepo" | "multi-repo"
    ) {
        return Err(HarnessError::Usage(format!(
            "`--layout {layout}` is not a layout\n{USAGE}"
        )));
    }
    let name = options.name.clone().unwrap_or_else(|| {
        root.file_name().map_or_else(
            || "project".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    });
    let owner = options.owner.as_deref().map(Owner::bare_login);
    if owner == Some("") {
        return Err(HarnessError::Usage(format!(
            "`--owner` needs a GitHub login\n{USAGE}"
        )));
    }
    let default_branch = if vcs == "git" && crate::git::is_checkout_root(root)? {
        crate::git::current_branch(root).ok().flatten()
    } else {
        None
    }
    .unwrap_or_else(|| "main".to_owned());
    Ok(Settings {
        name,
        owner: owner.map(str::to_owned),
        vcs,
        layout,
        default_branch,
        ..Settings::default()
    })
}

fn choose(root: &Path, all: &[Pack], options: &Options) -> Result<Choice, HarnessError> {
    let Some(named) = &options.packs else {
        let refs: Vec<&Pack> = all.iter().collect();
        return Ok(detect::choose(root, &refs, Asked::Detect));
    };
    let mut refs = Vec::new();
    for name in named.iter().filter(|name| !name.is_empty()) {
        let found = all
            .iter()
            .find(|pack| pack.meta.name == *name)
            .ok_or_else(|| {
                let known: Vec<&str> = all.iter().map(|pack| pack.meta.name.as_str()).collect();
                HarnessError::Usage(format!(
                    "no pack `{name}`; the packs are {}",
                    known.join(", ")
                ))
            })?;
        refs.push(found);
    }
    Ok(detect::choose(root, &refs, Asked::Named))
}

fn default_layout(vcs: &str, choice: &Choice) -> String {
    if vcs == "none" {
        "folder"
    } else if choice.units.is_empty() {
        "repo"
    } else {
        "monorepo"
    }
    .to_owned()
}

/// The applications: root packs, then unit packs, then `core` at the root.
fn applications<'a>(
    folder: &Path,
    all: &'a [Pack],
    choice: &Choice,
    project: &str,
) -> Result<Vec<Application<'a>>, HarnessError> {
    let find = |name: &str| {
        all.iter()
            .find(|pack| pack.meta.name == name)
            .ok_or_else(|| HarnessError::Usage(format!("no pack `{name}`")))
    };
    let root = Unit {
        name: project.to_owned(),
        path: ".".to_owned(),
    };
    let mut apps = Vec::new();
    for name in &choice.root {
        let pack = find(name)?;
        apps.push(Application {
            pack,
            unit: root.clone(),
            new: is_new(pack, folder),
        });
    }
    for unit in &choice.units {
        for name in &unit.packs {
            let pack = find(name)?;
            apps.push(Application {
                pack,
                new: is_new(pack, &folder.join(&unit.path)),
                unit: Unit {
                    name: unit.name.clone(),
                    path: unit.path.clone(),
                },
            });
        }
    }
    apps.push(Application {
        pack: find("core")?,
        unit: root,
        new: false,
    });
    Ok(apps)
}

fn used_names(apps: &[Application<'_>]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for app in apps {
        if !names.contains(&app.pack.meta.name) {
            names.push(app.pack.meta.name.clone());
        }
    }
    names
}

/// The text of `harness/project.toml`: the project's own, else the template's with the answers.
fn project_text(
    root: &Path,
    source: &Source,
    settings: &Settings,
    merged: &Merged,
) -> Result<(ProjectFile, String), HarnessError> {
    let path = root.join(PROJECT);
    if present(&path) {
        return Ok((ProjectFile::Kept, crate::config::read(&path)?));
    }
    let template = crate::config::read(&source.template().join(PROJECT))?;
    let mut text = project_file::render(&template, settings, &merged.seeds);
    // GitHub reads the first of these files only, so sync writes into the one the project has.
    let mut owners = crate::config::project::Project::default().forge.codeowners;
    if let Some(at) = owners.iter().position(|name| present(&root.join(name)))
        && at > 0
    {
        owners.swap(0, at);
        let list: Vec<String> = owners.iter().map(|name| format!("{name:?}")).collect();
        let list = format!("[{}]", list.join(", "));
        text = crate::scaffold::toml_text::set_key(&text, "forge", "codeowners", &list);
    }
    Ok((ProjectFile::New, text))
}

/// Checks every path init can write, for the project file `text`: its mark, the files of the
/// template and the packs, and what sync writes. The seed files lie beside the lock.
fn check_paths(
    root: &Path,
    source: &Source,
    packs: &[String],
    text: &str,
) -> Result<(), HarnessError> {
    let items = files::desired_with_project(root, source, packs, text)?;
    let paths = items.iter().map(|item| item.path.as_str());
    for path in paths.chain([unfinished::FILE]) {
        crate::scaffold::lock::checked_path(root, path)?;
    }
    let project = crate::config::project::Project::parse(text, &root.join(PROJECT))?;
    crate::sync::check_paths(root, &project)
}

/// True when anything stands at `path`: a file, a folder or a link, even a broken one. Init
/// keeps it as the project's and never writes through a link (`symlink_metadata`, not
/// `is_file`, which follows the link).
fn present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Installs the template and pack files.
fn install_files(
    root: &Path,
    source: &Source,
    lock: &mut Lock,
) -> Result<Vec<String>, HarnessError> {
    let mut lines = Vec::new();
    for name in &lock.packs {
        let pack = pack::load(&source.packs(), name)?;
        if !pack.meta.new_only.is_empty() && detect::detected_under(&pack, root) {
            lines.push(format!(
                "init: the project has {name} code, so these strict files of the {name} pack \
                 were not installed: {}; copy what you want from packs/{name}/files/",
                pack.meta.new_only.join(", ")
            ));
        }
    }
    let items = files::desired(root, source, &lock.packs)?;
    lines.extend(install_all(root, &items, &[PROJECT], lock)?);
    Ok(lines)
}

/// Writes `gates.toml`, `quality.toml` and `tools.toml` unless the project has them.
fn write_seeds(root: &Path, merged: &Merged, lock: &mut Lock) -> Result<Vec<String>, HarnessError> {
    let mut lines = Vec::new();
    for (path, text) in [
        ("harness/gates.toml", &merged.gates),
        ("harness/quality.toml", &merged.quality),
        ("harness/tools.toml", &merged.tools),
    ] {
        if present(&root.join(path)) {
            lines.push(format!("init: kept the project's {path}"));
        } else {
            crate::sync::write_inside(root, path, text)?;
        }
        let sha256 = crate::scaffold::lock::disk_digest(root, path).unwrap_or_default();
        lock.set(Entry {
            path: path.to_owned(),
            class: Class::Local,
            sha256,
            source: "init".to_owned(),
        });
    }
    Ok(lines)
}

/// Before `git init`, a new project has no merge base. A parent checkout
/// must not supply its settings. Keep the regular trusted render for an
/// existing checkout, including a linked worktree with a `.git` file.
fn render_initial(root: &Path) -> Result<Vec<crate::sync::Output>, HarnessError> {
    let project = crate::config::project::Project::load(root)?;
    if !crate::vcs::is_git(root, &project) || crate::git::is_checkout_root(root)? {
        return crate::sync::render(root);
    }
    let path = root.join(PROJECT);
    crate::sync::render_with(&crate::sync::Inputs {
        root,
        project: &project,
        raw: &crate::config::parse_toml(&crate::config::read(&path)?, &path)?,
        policy: &crate::policy::Policy::load(root)?,
        git: true,
    })
}

/// Runs `harness sync`, records the generated files, and writes the lock.
fn sync_and_lock(root: &Path, lock: &mut Lock) -> Result<Vec<String>, HarnessError> {
    let outputs = render_initial(root)?;
    let notes = crate::sync::notes(root, &outputs, "init")?;
    // An existing CI workflow is the project's own: it stays, and the generated copy goes next
    // to it (finding 10). The lock records the generated text, so a later sync replaces the
    // file only once it holds that text.
    let done = crate::sync::write_guarded(root, &outputs, crate::sync::Prior::KeepExisting)
        .inspect_err(|_| crate::sync::say_notes(&notes))?;
    for output in &outputs {
        lock.set(crate::scaffold::upgrade::generated(
            &output.path,
            &output.text,
        ));
    }
    lock.write(root)?;
    let mut lines = done.kept_lines(root, "init");
    lines.extend(notes);
    lines.push(format!(
        "init: sync wrote {} generated files",
        outputs.len() - done.kept.len()
    ));
    Ok(lines)
}

/// Writes `harness/workspace.toml` of a multi-repo root (design D-4), unless it exists: one
/// `[[repo]]` per folder under the root that has `.git`, a `harness/` folder or a file a pack
/// detects. The file is the project's own (local); init does not track it in the lock.
fn write_workspace(root: &Path, all: &[Pack]) -> Result<String, HarnessError> {
    if present(&root.join(crate::workspace::FILE)) {
        return Ok(format!(
            "init: kept the existing {}",
            crate::workspace::FILE
        ));
    }
    let refs: Vec<&Pack> = all.iter().collect();
    let mut repos: Vec<String> = std::fs::read_dir(root)
        .map_or_else(
            |_| Vec::new(),
            |entries| entries.flatten().map(|entry| entry.path()).collect(),
        )
        .into_iter()
        .filter(|dir| dir.is_dir() && !detect::skipped(dir))
        .filter(|dir| {
            dir.join(".git").exists()
                || dir.join("harness").is_dir()
                || detect::choose(dir, &refs, Asked::Detect) != Choice::default()
        })
        .filter_map(|dir| Some(dir.file_name()?.to_string_lossy().into_owned()))
        .filter(|name| name != "harness" && name != "docs")
        .collect();
    repos.sort();
    let mut text = String::from(
        "# The repos of this multi-repo workspace (docs/layouts.md of the docs pack). Each repo\n\
         # has its own harness: run `harness init` inside it.\nversion = 1\n",
    );
    for repo in &repos {
        text.push_str("\n[[repo]]\npath = \"");
        text.push_str(repo);
        text.push_str("\"\n");
    }
    crate::sync::write_inside(root, crate::workspace::FILE, &text)?;
    Ok(format!(
        "init: {} lists {}; run `harness init` in each repo that has no harness/",
        crate::workspace::FILE,
        if repos.is_empty() {
            "no repo yet".to_owned()
        } else {
            repos.join(", ")
        }
    ))
}

#[cfg(test)]
mod existing_files;
#[cfg(test)]
mod rerun;
#[cfg(test)]
mod tests;
