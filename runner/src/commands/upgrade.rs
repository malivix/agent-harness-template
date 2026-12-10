//! `harness upgrade [--from <dir> | <dir>] [--check]` (design D-3): moves the project to the
//! template at `<dir>` (else the [`source::resolve`] default).
//!
//! It runs the migrations above the lock's version, plans each file (add, update, keep,
//! skip-edited, skip-local, remove, leave-edited), carries the plan out, writes a
//! `.harness-new` copy next to each edited file, warns when the packs now give different seed
//! files (written as `.harness-new` too), names the refusals of the template that the
//! project's own `harness/policy.toml` lacks, runs `harness sync`, and updates the lock. With
//! `--check` it changes nothing, prints the plan, and exits 1 when an upgrade is due.

mod policy_notice;

use std::path::{Path, PathBuf};

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::pack::merge::{Application, merge_for};
use crate::pack::render::Unit;
use crate::pack::{self, Pack};
use crate::scaffold::install::NEW_SUFFIX;
use crate::scaffold::lock::{Class, Entry, Lock, digest, disk_digest};
use crate::scaffold::source::{self, Source};
use crate::scaffold::upgrade::{self, Action, Planned};
use crate::scaffold::{files, migrations};

const USAGE: &str = "usage: harness upgrade [--from <dir> | <dir>] [--check]";

/// Whether the upgrade writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Carry the plan out.
    Apply,
    /// Print the plan only.
    Check,
}

fn parse(args: &[String]) -> Result<(Option<PathBuf>, Mode), HarnessError> {
    let mut from = None;
    let mut mode = Mode::Apply;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--check" => mode = Mode::Check,
            "--from" => {
                let dir = rest
                    .next()
                    .ok_or_else(|| HarnessError::Usage(USAGE.to_owned()))?;
                from = Some(PathBuf::from(dir));
            }
            dir if !dir.starts_with('-') && from.is_none() => from = Some(PathBuf::from(dir)),
            _ => return Err(HarnessError::Usage(USAGE.to_owned())),
        }
    }
    Ok((from, mode))
}

/// Runs `upgrade` in the current checkout.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let (from, mode) = parse(args)?;
    let root = crate::repo::toplevel()?;
    let source = source::resolve(from.as_deref())?;
    run_in(&root, &source, mode)
}

/// Upgrades the project at `root` to `source`.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for a project with no lock, and the config and environment
/// errors of the plan, the migrations and sync.
pub fn run_in(root: &Path, source: &Source, mode: Mode) -> Result<Report, HarnessError> {
    let mut lock = Lock::load(root)?.ok_or_else(|| {
        HarnessError::Usage("no harness/harness.lock here; run `harness init` first".to_owned())
    })?;
    let mut lines = vec![format!(
        "upgrade: template {} -> {}",
        lock.template_version, source.version
    )];
    for (version, migration) in
        migrations::pending(&source.dir, &lock.template_version, &source.version)?
    {
        if mode == Mode::Check {
            lines.push(format!("migrate: {version} would run"));
        } else {
            lines.extend(migrations::apply(root, &mut lock, &migration)?);
        }
    }
    let items = files::desired(root, source, &lock.packs)?;
    let plan = upgrade::plan(root, &items, &lock)?;
    lines.extend(plan_lines(&plan));
    let due =
        plan.iter().any(|step| step.action.is_drift()) || source.version != lock.template_version;
    let mut notice = policy_notice::lines(root, source);
    notice.extend(pin_notice(root, source));
    if mode == Mode::Check {
        lines.extend(notice);
        lines.push(if due {
            "upgrade: an upgrade is due; run harness upgrade".to_owned()
        } else {
            "upgrade: up to date".to_owned()
        });
        let code = if due {
            ExitCode::Failed
        } else {
            ExitCode::Success
        };
        return Ok(Report { lines, code });
    }
    lines.extend(upgrade::apply(root, &plan, &mut lock)?);
    lines.extend(seed_changes(root, source, &mut lock)?);
    lock.template_version.clone_from(&source.version);
    let outputs = crate::sync::render(root)?;
    let notes = crate::sync::notes(root, &outputs, "upgrade")?;
    // A CI workflow or git hook that no longer holds what sync last wrote is the project's:
    // it stays, and the generated copy goes next to it (finding 10).
    let digests: std::collections::BTreeMap<String, String> = lock
        .files
        .iter()
        .filter(|entry| entry.class == crate::scaffold::lock::Class::Generated)
        .map(|entry| (entry.path.clone(), entry.sha256.clone()))
        .collect();
    let done = crate::sync::write_guarded(root, &outputs, crate::sync::Prior::Recorded(&digests))?;
    lines.extend(done.kept_lines(root, "upgrade"));
    for output in outputs
        .iter()
        .filter(|output| !done.kept.contains(&output.path))
    {
        lock.set(upgrade::generated(&output.path, &output.text));
    }
    lock.write(root)?;
    lines.extend(notes);
    lines.extend(notice);
    lines.push(format!(
        "upgrade: done; lock at template {}",
        source.version
    ));
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}

/// What to do when CI installs the runner from another commit than the template's: that runner
/// would judge the files this upgrade writes. `sync` reads the pin from the merge base (ruling
/// R-80), so the pin lands first, in its own pull request.
fn pin_notice(root: &Path, source: &Source) -> Option<String> {
    let project = crate::config::project::Project::load(root).ok()?;
    let repo = project.harness.template_repo.trim();
    let commit = source.published_commit()?;
    let pinned = project.harness.runner_rev.trim() == commit;
    let own_install = !project.ci.install_harness.trim().is_empty();
    if repo != source.origin_url() || pinned || own_install {
        return None;
    }
    // CI refuses a runner of another version than the merge base's `runner_version`.
    let version = match project.project.runner_version.as_deref() {
        Some(version) if version.trim().trim_start_matches('v') != source.version => {
            format!(
                " and runner_version = \"{}\" under [project]",
                source.version
            )
        }
        _ => String::new(),
    };
    Some(format!(
        "upgrade: CI installs another runner than this template's; first merge a pull request \
         that sets runner_rev = \"{commit}\" under [harness]{version} in harness/project.toml. \
         Then update this branch from the default branch, run harness sync and commit the upgrade"
    ))
}

/// One line per file whose action is not `keep` or `skip-local`, then the count per action.
fn plan_lines(plan: &[Planned]) -> Vec<String> {
    let mut lines: Vec<String> = plan
        .iter()
        .filter(|step| !matches!(step.action, Action::Keep | Action::SkipLocal))
        .map(|step| format!("{:<12} {}", step.action.as_str(), step.path))
        .collect();
    let mut counts = Vec::new();
    for action in [
        Action::Add,
        Action::Update,
        Action::Keep,
        Action::SkipEdited,
        Action::SkipLocal,
        Action::Remove,
        Action::LeaveEdited,
    ] {
        let count = plan.iter().filter(|step| step.action == action).count();
        counts.push(format!("{} {count}", action.as_str()));
    }
    lines.push(format!("plan: {}", counts.join(", ")));
    lines
}

/// The units the packs apply to, with their packs: a folder unit as it is, a file glob unit at
/// its folder part, and a folder glob unit once per folder it matches (named after the folder),
/// so a per-unit step never gets a glob as its `dir`.
fn pack_units<'a>(
    root: &Path,
    project: &'a crate::config::project::Project,
) -> Vec<(Unit, &'a [String])> {
    let mut out = Vec::new();
    for unit in project.units.iter().filter(|unit| !unit.packs.is_empty()) {
        for package in crate::verify::packages::unit_packages(root, unit) {
            let path = package.dir.to_string_lossy().replace('\\', "/");
            out.push((
                Unit {
                    name: package.name,
                    path,
                },
                unit.packs.as_slice(),
            ));
        }
    }
    out
}

/// Writes a `.harness-new` copy of each seed file the packs now give differently from the
/// text the lock recorded, and records the new text's digest.
fn seed_changes(
    root: &Path,
    source: &Source,
    lock: &mut Lock,
) -> Result<Vec<String>, HarnessError> {
    let project = crate::config::project::Project::load(root)?;
    let packs: Vec<Pack> = lock
        .packs
        .iter()
        .map(|name| pack::load(&source.packs(), name))
        .collect::<Result<_, _>>()?;
    let find = |name: &str| packs.iter().find(|pack| pack.meta.name == name);
    let base = Unit {
        name: project.project.name.clone(),
        path: ".".to_owned(),
    };
    let mut apps: Vec<Application<'_>> = Vec::new();
    for name in project.project.packs.iter().filter(|name| *name != "core") {
        if let Some(pack) = find(name) {
            apps.push(Application {
                pack,
                unit: base.clone(),
            });
        }
    }
    for (unit, unit_packs) in pack_units(root, &project) {
        for name in unit_packs {
            if let Some(pack) = find(name) {
                apps.push(Application {
                    pack,
                    unit: unit.clone(),
                });
            }
        }
    }
    if let Some(pack) = find("core") {
        apps.push(Application { pack, unit: base });
    }
    let branch = project
        .workspace
        .default_branch
        .as_deref()
        .unwrap_or("main");
    let merged = merge_for(&apps, branch, &project.harness.crate_dir)?;
    let mut lines = Vec::new();
    for (path, text) in [
        ("harness/gates.toml", &merged.gates),
        ("harness/quality.toml", &merged.quality),
        ("harness/tools.toml", &merged.tools),
    ] {
        let sha256 = digest(text.as_bytes());
        if lock.entry(path).is_some_and(|entry| entry.sha256 == sha256) {
            continue;
        }
        if disk_digest(root, path).as_deref() != Some(sha256.as_str()) {
            let copy = format!("{path}{NEW_SUFFIX}");
            crate::sync::write_file(&root.join(&copy), text)?;
            lines.push(format!(
                "upgrade: the packs now give {copy}; merge what you want into {path}"
            ));
        }
        lock.set(Entry {
            path: path.to_owned(),
            class: Class::Local,
            sha256,
            source: "packs".to_owned(),
        });
    }
    Ok(lines)
}

#[cfg(test)]
mod tests;
