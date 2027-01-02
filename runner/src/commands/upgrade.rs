//! `harness upgrade [--from <dir> | <dir>] [--packs <a,b> | --check]` (design D-3): moves the
//! project to the template at `<dir>` (else the [`source::resolve`] default).
//!
//! It runs the migrations above the lock's version, plans each file (add, update, keep,
//! skip-edited, skip-local, remove, leave-edited, leave-linked), carries the plan out, writes a
//! `.harness-new` copy next to each edited file, updates the gates, rows and tools that nobody
//! edited (else it writes their new defaults as `.harness-new` too), names the refusals of the template that the
//! project's own `harness/policy.toml` lacks, runs `harness sync`, and updates the lock. With
//! `--packs` it first adds those language packs (`add_packs`); a pack that a person added to
//! `packs` in `harness/project.toml` is added the same way. With `--check` it changes nothing,
//! prints the plan, and exits 1 when an upgrade is due.

mod add_packs;
mod policy_notice;
mod sections;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::Report;
use crate::config::gates::GatesFile;
use crate::exit::{ExitCode, HarnessError};
use crate::pack::merge::{Application, Merged, NEW, is_new, merge_for};
use crate::pack::render::Unit;
use crate::pack::{self, Pack};
use crate::scaffold::install::{self, NEW_SUFFIX};
use crate::scaffold::lock::{Class, Entry, Lock, digest, disk_digest};
use crate::scaffold::source::{self, Source};
use crate::scaffold::upgrade::{self, Action, Coming, Planned};
use crate::scaffold::{files, migrations};

pub(super) const USAGE: &str =
    "usage: harness upgrade [--from <dir> | <dir>] [--packs <a,b> | --check]";

/// Whether the upgrade writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Carry the plan out.
    Apply,
    /// Print the plan only.
    Check,
}

/// The packs of a command line, beside the source and the mode [`parse`] gives.
fn parse_packs(args: &[String]) -> Result<(Vec<String>, Vec<String>), HarnessError> {
    let mut rest = args.to_vec();
    let Some(at) = rest.iter().position(|arg| arg == "--packs") else {
        return Ok((rest, Vec::new()));
    };
    let names: Vec<String> = rest
        .get(at + 1)
        .into_iter()
        .flat_map(|names| names.split(','))
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    let bad = names.iter().any(|name| name.starts_with('-'));
    if names.is_empty() || bad || rest.iter().any(|arg| arg == "--check") {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    }
    rest.drain(at..=at + 1);
    Ok((rest, names))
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

/// Refuses a template folder of a newer version than the `running` program: that program cannot
/// read what the newer template adds, and its own error would not name the cause.
fn check_program(source: &str, running: &str) -> Result<(), HarnessError> {
    if migrations::version_key(source) <= migrations::version_key(running) {
        return Ok(());
    }
    Err(HarnessError::Environment {
        what: format!("this harness is {running}, older than the template folder ({source})"),
        install: format!("install harness {source} first, then repeat the command"),
    })
}

/// Runs `upgrade` in the current checkout.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let (args, packs) = parse_packs(args)?;
    let (from, mode) = parse(&args)?;
    let root = crate::repo::toplevel()?;
    let source = source::resolve(from.as_deref())?;
    check_program(&source.version, super::verify::runner_pin::RUNNING)?;
    run_with(&root, &source, mode, &packs)
}

/// Upgrades the project at `root` to `source`.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for a project with no lock, and the config and environment
/// errors of the plan, the migrations and sync.
/// Returns [`HarnessError::PendingCopy`] if an existing proposal cannot be reused.
pub fn run_in(root: &Path, source: &Source, mode: Mode) -> Result<Report, HarnessError> {
    run_with(root, source, mode, &[])
}

/// [`run_in`] that also adds the language packs `asked`.
fn run_with(
    root: &Path,
    source: &Source,
    mode: Mode,
    asked: &[String],
) -> Result<Report, HarnessError> {
    crate::user_settings::check(root)?;
    let mut lock = Lock::load(root)?.ok_or_else(|| {
        HarnessError::Usage("no harness/harness.lock here; run `harness init` first".to_owned())
    })?;
    let Preparation {
        mut lines,
        projected,
        packs_due,
        packs,
    } = migrate_and_add(root, source, mode, asked, &mut lock)?;
    let names = planned_packs(&lock, mode, &packs);
    let items = match &projected {
        Some(text) => files::desired_with_project(root, source, &names, text)?,
        None => files::desired(root, source, &names)?,
    };
    let instructions = sections::plan(root, source, projected.as_deref())?;
    let coming = coming(root, source, &items, &lock, &instructions);
    let plan = upgrade::plan(root, &items, &lock, &coming)?;
    lines.extend(plan_lines(&plan));
    let merged = seeds(root, source, &lock, projected.as_deref())?;
    let defaults = seed_changes(root, &lock, &merged);
    let copies = check_copies(root, &plan, &defaults);
    lines.extend_from_slice(&instructions.lines);
    let due = plan.iter().any(|step| step.action.is_drift())
        || source.version != lock.template_version
        || packs_due
        || instructions.is_due()
        || !defaults.is_empty();
    let from = lock.template_version.clone();
    let (pins, mut notice) = notices(root, source, &from, (projected.as_deref(), mode))?;
    notice.extend(queue_notice(root));
    if mode == Mode::Check {
        let project_file = root.join(crate::config::project::FILE);
        let text = projected.map_or_else(|| crate::config::read(&project_file), Ok)?;
        let (settings, _, _) = crate::sync::render_settings(root, &text, None)?;
        lines.extend(defaults.iter().map(SeedChange::preview));
        lines.extend(new_steps(root, &defaults));
        lines.extend(pending_copy_notice(root, &lock));
        lines.extend(hooks_notice(root, source, &lock));
        lines.extend(notice);
        let code = if due {
            ExitCode::Failed
        } else {
            ExitCode::Success
        };
        lines.extend(preview_end(copies.err(), code, &settings.held));
        super::sync::note_held(&mut lines, &settings.held);
        return Ok(Report::text(lines, code));
    }
    copies?;
    lines.extend(upgrade::apply(root, &plan, &mut lock)?);
    let steps = new_steps(root, &defaults);
    for change in defaults {
        lines.extend(change.apply(root, &mut lock)?);
    }
    lines.extend(steps);
    instructions.apply(root)?;
    lock.template_version.clone_from(&source.version);
    pins.apply(root)?;
    let held = sync_upgrade(root, &mut lock, &mut lines)?;
    lines.extend(notice);
    lines.push(format!(
        "upgrade: done; lock at template {}",
        source.version
    ));
    super::sync::note_held(&mut lines, &held);
    Ok(Report::text(lines, ExitCode::Success))
}

/// The agent map after this upgrade and the local texts that the template shipped before. A source
/// or a project without one of the files gives an empty part.
fn coming(
    root: &Path,
    source: &Source,
    items: &[files::Item],
    lock: &Lock,
    instructions: &sections::Renewal,
) -> Coming {
    use crate::sync::{AGENTS_TEMPLATE, agents_md};
    let shipped = std::fs::read_to_string(source.dir.join(upgrade::SHIPPED_LOCAL));
    let shipped = shipped
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    let map = || {
        let (path, new) = instructions.map();
        let text = new.map_or_else(
            || std::fs::read_to_string(root.join(path)).ok(),
            |new| Some(new.to_owned()),
        )?;
        let found = disk_digest(root, AGENTS_TEMPLATE);
        let locked = lock.entry(AGENTS_TEMPLATE).map(|entry| &entry.sha256);
        let item = items.iter().find(|item| item.path == AGENTS_TEMPLATE);
        let template = match item.map(|item| &item.body) {
            Some(files::Body::Bytes(bytes)) if found.is_none() || found.as_ref() == locked => {
                String::from_utf8(bytes.clone()).ok()?
            }
            _ => std::fs::read_to_string(root.join(AGENTS_TEMPLATE)).ok()?,
        };
        let block = agents_md::managed(&template)?;
        let text = crate::sync::replace_block(Some(&text), block, agents_md::START, agents_md::END);
        Some((PathBuf::from(path), text))
    };
    Coming {
        map: map(),
        shipped,
    }
}

/// The pins to set, and what the project itself must do for this upgrade: rules that its policy
/// lacks and pins that only it knows. `projected` is the project file as a read-only check expects
/// it after the migrations.
fn notices(
    root: &Path,
    source: &Source,
    from: &str,
    (projected, mode): (Option<&str>, Mode),
) -> Result<(Pins, Vec<String>), HarnessError> {
    use crate::config::project::{FILE, Project};
    let project = match projected {
        Some(text) => Ok(Project::parse(text, &root.join(FILE))?),
        None => Project::load(root),
    };
    let pins = project.as_ref().ok().map(|own| {
        let merged = merged_install_line(root, own);
        pins_for(own, &merged, source, from)
    });
    let git = project
        .as_ref()
        .is_ok_and(|own| crate::vcs::is_git(root, own));
    let ci = ci_notice(root, project.as_ref().ok());
    let mut lines = policy_notice::with_project(root, source, project);
    let pins = match pins.transpose() {
        Ok(pins) => pins.unwrap_or_default(),
        Err(why) => {
            lines.push(why);
            Pins::default()
        }
    };
    lines.extend(pins.lines(mode));
    if pins != Pins::default() && git {
        lines.push(
            "upgrade: CI checks the runner change with the previous runner. If it cannot read the \
             new settings, merge only the runner settings first. After merging, update your \
             branch and run harness sync with the new runner."
                .to_owned(),
        );
    }
    lines.extend(ci);
    Ok((pins, lines))
}

/// Keep project workflows, record the generated digests and write the lock last.
fn sync_upgrade(
    root: &Path,
    lock: &mut Lock,
    lines: &mut Vec<String>,
) -> Result<Vec<String>, HarnessError> {
    let crate::sync::Rendered { outputs, held, .. } = crate::sync::render_held(root, None)?;
    let notes = crate::sync::notes(root, &outputs, "upgrade")?;
    // A CI workflow that no longer holds what sync last wrote is the project's:
    // it stays, and the generated copy goes next to it (finding 10).
    let digests: std::collections::BTreeMap<String, String> = lock
        .files
        .iter()
        .filter(|entry| entry.class == crate::scaffold::lock::Class::Generated)
        .map(|entry| (entry.path.clone(), entry.sha256.clone()))
        .collect();
    let done = crate::sync::write_guarded(root, &outputs, crate::sync::Prior::Recorded(&digests))
        .inspect_err(|_| crate::sync::say_notes(&notes))?;
    lines.extend(done.kept_lines(root, "upgrade"));
    for output in outputs
        .iter()
        .filter(|output| !done.kept.contains(&output.path))
    {
        lock.set(upgrade::generated(&output.path, &output.text));
    }
    lock.write(root)?;
    lines.extend(notes);
    Ok(held)
}

/// The packs the file plan uses. A read-only plan shows the files of the packs it would add,
/// as the upgrade installs them; an applied upgrade has added them to the lock already.
fn planned_packs(lock: &Lock, mode: Mode, added: &[String]) -> Vec<String> {
    let mut names = lock.packs.clone();
    if mode == Mode::Check {
        for name in added {
            add_packs::add_name(&mut names, name);
        }
    }
    names
}

struct Preparation {
    lines: Vec<String>,
    projected: Option<String>,
    packs_due: bool,
    /// The packs added, or for a check the packs that would be added.
    packs: Vec<String>,
}

/// Checks every path the upgrade can write, in both modes and before its first change: the
/// files a pack addition edits, what sync writes, the lock and the file plan. `text` is the
/// project file as the migrations and the addition leave it, when they change it.
fn check_paths(
    root: &Path,
    source: &Source,
    lock: &Lock,
    packs: &[String],
    text: Option<String>,
) -> Result<(), HarnessError> {
    for file in add_packs::FILES.iter().filter(|_| !packs.is_empty()) {
        crate::scaffold::lock::checked_file(root, file)?;
    }
    let text = match text {
        Some(text) => text,
        None => crate::config::read(&root.join(crate::config::project::FILE))?,
    };
    let (settings, _, _) = crate::sync::render_settings(root, &text, None)?;
    crate::sync::check_paths(root, &settings.project)?;
    let names = planned_packs(lock, Mode::Check, packs);
    let items = files::desired_with_project(root, source, &names, &text)?;
    for step in upgrade::plan(root, &items, lock, &Coming::default())? {
        // The copy of an edited file goes next to it.
        if matches!(
            step.action,
            Action::Add | Action::Update | Action::SkipEdited
        ) {
            crate::scaffold::lock::checked_path(root, &step.path)?;
        }
    }
    Ok(())
}

/// Check the requested packs against the migrated settings. For a read-only check, return
/// the projected project file so that the file plan and notices use the same settings.
fn migrate_and_add(
    root: &Path,
    source: &Source,
    mode: Mode,
    asked: &[String],
    lock: &mut Lock,
) -> Result<Preparation, HarnessError> {
    let mut lines = vec![format!(
        "upgrade: template {} -> {}",
        lock.template_version, source.version
    )];
    let pending = migrations::pending(&source.dir, &lock.template_version, &source.version)?;
    // A pack that took over template files the lock holds: adding it keeps those files.
    let adopted = migrations::adoptions(&source.dir, &source.packs(), lock)?;
    for name in &adopted {
        lines.push(format!(
            "migrate: adopt pack {name}; the lock holds files it now installs"
        ));
    }
    let asked: Vec<String> = asked.iter().cloned().chain(adopted).collect();
    let asked = asked.as_slice();
    // Reject incompatible packs before the first move. Plan again after migration because
    // a key or file move can change the local settings that the addition must preserve.
    let preview = migrations::preview_project(root, &pending)?;
    let mut packs = add_packs::wanted(root, asked, lock, preview.as_deref())?;
    let mut text = preview.clone();
    if mode == Mode::Apply && !packs.is_empty() {
        let addition = add_packs::plan(root, source, &packs, lock, text)?;
        text = Some(addition.project().to_owned());
    }
    migrations::check_paths(root, &pending)?;
    check_paths(root, source, lock, &packs, text)?;
    for (version, migration) in &pending {
        if mode == Mode::Check {
            lines.push(format!("migrate: {version} would run"));
            for rename in &migration.rename {
                lines.push(format!(
                    "migrate: may rename {} to {}",
                    rename.from, rename.to
                ));
            }
        } else {
            lines.extend(migrations::apply(root, lock, migration)?);
        }
    }
    if mode == Mode::Check && pending.iter().any(|(_, step)| !step.rename.is_empty()) {
        lines.push(
            "migrate: The plan shows paths before file moves. Check links after each move."
                .to_owned(),
        );
    }
    if mode == Mode::Apply && !pending.is_empty() {
        packs = add_packs::wanted(root, asked, lock, None)?;
    }
    if mode == Mode::Apply && !packs.is_empty() {
        let addition = add_packs::plan(root, source, &packs, lock, None)?;
        lines.push(addition.apply(root, lock)?);
    } else if !packs.is_empty() {
        lines.push(format!("packs: {} would be added", packs.join(", ")));
    }
    let projected = preview.filter(|_| mode == Mode::Check);
    Ok(Preparation {
        lines,
        projected,
        packs_due: !packs.is_empty(),
        packs,
    })
}

/// Changes proposed for the next runner. The trusted copy still decides what CI installs.
#[derive(Debug, Default, PartialEq, Eq)]
struct Pins {
    /// `(table, key, value)` of each pin in harness/project.toml that the upgrade sets itself.
    set: Vec<(&'static str, &'static str, String)>,
    /// Each pin that only the project knows.
    open: Vec<String>,
    /// The version that a line of the project's own must install, in a pull request before this one,
    /// and whether that line says which version it installs.
    first: Option<(String, bool)>,
}

impl Pins {
    fn lines(&self, mode: Mode) -> Vec<String> {
        let set = self.set.iter().map(|(table, key, value)| {
            let does = if mode == Mode::Check {
                "would pin"
            } else {
                "pinned"
            };
            format!("upgrade: {does} {key} = \"{value}\" under [{table}] in harness/project.toml")
        });
        let open = (!self.open.is_empty()).then(|| {
            format!(
                "upgrade: set {} in harness/project.toml and run harness sync, in this same pull \
                 request; until then CI installs the old runner",
                self.open.join(", ")
            )
        });
        let first = self.first.as_ref().map(|(new, says)| {
            let done = if *says {
                String::new()
            } else {
                format!(". When it already installs {new}, the first is done")
            };
            format!(
                "upgrade: this needs two pull requests, because CI installs the runner with a line \
                 of your own and takes it from the default branch. In the first, change only \
                 install_harness under [ci] in harness/project.toml, so that it installs {new}, \
                 and merge it. The upgrade is the second; until then CI installs the old runner{done}"
            )
        });
        set.chain(open).chain(first).collect()
    }

    fn apply(&self, root: &Path) -> Result<(), HarnessError> {
        if self.set.is_empty() {
            return Ok(());
        }
        let path = root.join(crate::config::project::FILE);
        let mut text = crate::config::read(&path)?;
        for (table, key, value) in &self.set {
            let value = crate::pack::render::string(value);
            text = crate::scaffold::toml_text::set_key(&text, table, key, &value);
        }
        crate::sync::write_inside(root, crate::config::project::FILE, &text)
    }
}

/// The install line that CI takes for a pull request of this branch: the one at its merge base. A
/// project without Git or without that commit has only its own.
fn merged_install_line(root: &Path, project: &crate::config::project::Project) -> String {
    let own = &project.ci.install_harness;
    if own.trim().is_empty() || !root.join(".git").exists() {
        return own.clone();
    }
    let base = crate::git::merge_base(root, project.default_branch());
    let base = base.ok().flatten();
    let trusted = crate::config::project::Project::load_trusted(root, base.as_deref(), project);
    trusted.map_or_else(|_unread| own.clone(), |found| found.ci.install_harness)
}

/// Whether a line of the project's own installs the version `new`. `None` when it names no version
/// and no commit, such as `make install-harness`.
fn line_installs(line: &str, new: &str, commit: Option<&str>) -> Option<bool> {
    use crate::config::project::pins::{is_commit, is_version};
    let words = line.split(|sign: char| !(sign.is_ascii_alphanumeric() || ".-".contains(sign)));
    let mut known = None;
    for word in words.map(|word| word.trim_matches(['.', '-'])) {
        let is_new = word.strip_prefix('v').unwrap_or(word) == new || Some(word) == commit;
        if is_new {
            return Some(true);
        }
        if is_version(word) || is_commit(word) {
            known = Some(false);
        }
    }
    known
}

/// The pins that `project` needs for `source`. `from` is the version of the lock and `merged` the
/// install line of [`merged_install_line`].
///
/// # Errors
///
/// Returns the line that says that this template folder is older than the pinned runner.
fn pins_for(
    project: &crate::config::project::Project,
    merged: &str,
    source: &Source,
    from: &str,
) -> Result<Pins, String> {
    let (harness, ci, new) = (&project.harness, &project.ci, &source.version);
    let pinned = project.project.runner_version.as_deref();
    let pinned = pinned.unwrap_or_default().trim().trim_start_matches('v');
    if migrations::version_key(pinned) > migrations::version_key(new) {
        return Err(format!(
            "upgrade: this template folder ({new}) is older than the runner that \
             harness/project.toml pins ({pinned}); update the folder and repeat the command"
        ));
    }
    let mut pins = Pins::default();
    let own_crate = !harness.crate_dir.trim_matches('/').is_empty();
    let own_install = !ci.install_harness.trim().is_empty();
    let installs = !harness.template_repo.trim().is_empty();
    if own_crate && (own_install || !installs) || !own_install && !installs && pinned.is_empty() {
        return Ok(pins);
    }
    // Without a version pin, the version that the project comes from tells whether CI installs an
    // old runner.
    let due = (if pinned.is_empty() { from } else { pinned }) != new;
    if due {
        pins.set.push(("project", "runner_version", new.clone()));
    }
    let rev = harness.runner_rev.trim();
    let tag =
        format!("the commit of tag v{new} (git ls-remote <template_repo> 'refs/tags/v{new}^{{}}')");
    if own_install {
        // Only update the commit in a recognized install line.
        let line = ci.install_harness.as_str();
        let commit = commit_in(&harness.template_repo, source);
        match (crate::config::project::pins::revision_in(line), commit) {
            (Some(own), Some(commit)) if own != commit => {
                let line = crate::config::project::pins::with_revision(line, &commit);
                pins.set
                    .extend(line.map(|line| ("ci", "install_harness", line)));
            }
            (Some(_), None) if due => {
                pins.open
                    .push(format!("in install_harness under [ci] {tag}"));
            }
            (None, commit) if due => {
                let done = line_installs(merged, new, commit.as_deref());
                pins.first = (done != Some(true)).then(|| (new.clone(), done.is_some()));
            }
            _ => {}
        }
    } else if installs && let Some(commit) = commit_in(&harness.template_repo, source) {
        if rev != commit {
            pins.set.push(("harness", "runner_rev", commit));
        }
    } else if installs && due && !rev.is_empty() {
        // The tag of the version names the commit that this folder cannot name.
        pins.open
            .push(format!("runner_rev = {tag} under [harness]"));
    }
    let has_digest = !ci.runner_fingerprint.is_empty() || !ci.runner_archive.is_empty();
    if has_digest && pins != Pins::default() {
        pins.open
            .push("the new runner's runner_fingerprint and runner_archive under [ci]".to_owned());
    }
    Ok(pins)
}

/// The commit of the template folder when it is a clone of `repo` and that repository has the
/// commit. A downloaded release, a shallow clone or a clone of another repository has none.
fn commit_in(repo: &str, source: &Source) -> Option<String> {
    fn plain(url: &str) -> &str {
        let url = url.trim().trim_end_matches('/');
        url.strip_suffix(".git").unwrap_or(url)
    }
    let (origin, commit) = source.origin();
    (plain(repo) == plain(&origin) && !commit.is_empty()).then_some(commit)
}

/// What changes for a project whose workflows an older version wrote. The forge holds the branch
/// rules, so only its owner can change them.
fn ci_notice(root: &Path, project: Option<&crate::config::project::Project>) -> Vec<String> {
    let written = |path: &str| {
        std::fs::read_to_string(root.join(path))
            .ok()
            .filter(|text| text.starts_with("# Written by `harness sync`"))
    };
    let mut lines = Vec::new();
    let old = |text: &String| text.contains("\n  fast:\n") && text.contains("\n  full:\n");
    if written(crate::sync::ci::CI).as_ref().is_some_and(old) {
        lines.push(
            "ci: one job runs all checks once, in place of `fast` and `full`. It has the name that \
             branch rules ask for, `required` by default. A rule that names `fast` or `full` waits \
             without end, so remove those two from it"
                .to_owned(),
        );
    }
    let path = crate::sync::ci::SCHEDULED;
    let nightly = project.is_some_and(|own| !own.ci.schedule.is_empty());
    if !nightly && written(path).is_some() {
        lines.push(format!(
            "ci: no nightly run is set up by default. Delete {path}, or keep it: add schedule = \
             [\"17 3 * * *\"] under [ci] in harness/project.toml and run harness sync"
        ));
    }
    lines
}

/// Git hooks of an older version run this runner on the files of that version. It refuses them,
/// so the hooks stop each commit until the upgrade is applied, also the one that sets a new pin.
fn hooks_notice(root: &Path, source: &Source, lock: &Lock) -> Option<String> {
    let version = migrations::version_key;
    if version(&source.version) <= version(&lock.template_version) {
        return None;
    }
    let project = crate::config::project::Project::load(root).ok()?;
    let hooks = |checkout: &Path| {
        super::doctor::tracked_hooks(checkout, &project)
            .ok()
            .flatten()
    };
    // A worktree shares the setting, which can name the folder of the main checkout.
    let (scope, folder) =
        hooks(root).or_else(|| hooks(&crate::git::main_checkout_of(root).ok()?))?;
    let hook = std::fs::read_to_string(root.join(&folder).join("pre-commit")).ok()?;
    hook.contains("harness verify").then(|| {
        format!(
            "upgrade: the Git hooks in {folder} stop each commit until the upgrade is applied; \
             first the owner runs: {}",
            super::doctor::unset_hooks(&scope)
        )
    })
}

/// The owner queue is the project's own page, so no upgrade changes it, and one of an older version
/// sends agents to a command that is gone.
fn queue_notice(root: &Path) -> Option<String> {
    let page = std::fs::read(root.join("docs/owner-queue.md")).ok()?;
    let page = String::from_utf8_lossy(&page);
    page.contains("harness owner-queue").then(|| {
        "upgrade: docs/owner-queue.md names the removed command `harness owner-queue`; let it say: \
         add a row to the Open table by hand"
            .to_owned()
    })
}

/// Keep a pending copy and its help on the same lines as an actual upgrade.
fn preview_end(error: Option<HarnessError>, code: ExitCode, held: &[String]) -> Vec<String> {
    if let Some(error) = error {
        let mut lines = error.message().lines();
        if let Some(first) = lines.first_mut() {
            *first = format!("upgrade: {first}");
        }
        return lines;
    }
    let result = if code == ExitCode::Failed {
        "upgrade: an upgrade is due; run harness upgrade"
    } else if !held.is_empty() {
        "upgrade: no template changes due"
    } else {
        "upgrade: up to date"
    };
    vec![result.to_owned()]
}

/// A previous upgrade can leave a copy beside a local edit even after the lock
/// advances. Check only names from the lock. Never read or follow the copy.
fn pending_copy_notice(root: &Path, lock: &Lock) -> Option<String> {
    let mut copies = lock.files.iter().filter_map(|file| {
        let name = format!("{}{NEW_SUFFIX}", file.path);
        let path = crate::scaffold::lock::checked_path(root, &name).ok()?;
        let kind = std::fs::symlink_metadata(path).ok()?.file_type();
        (kind.is_file() || kind.is_symlink()).then_some(name)
    });
    let first = copies.next()?;
    let count = 1 + copies.count();
    Some(if count == 1 {
        format!("upgrade: review {first}")
    } else {
        format!("upgrade: review {count} copies with suffix {NEW_SUFFIX}. Start with {first}")
    })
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
        Action::LeaveLinked,
    ] {
        let count = plan.iter().filter(|step| step.action == action).count();
        counts.push(format!("{} {count}", action.as_str()));
    }
    lines.push(format!("plan: {}", counts.join(", ")));
    lines
}

/// A unit and the packs that apply to it.
type UnitPacks<'a> = (Unit, &'a [String]);

/// The units the packs apply to, with their packs: a folder unit as it is, a file glob unit at
/// its folder part, and a folder glob unit once per folder it matches (named after the folder),
/// so a per-unit step never gets a glob as its `dir`.
fn pack_units<'a>(
    root: &Path,
    project: &'a crate::config::project::Project,
) -> Result<Vec<UnitPacks<'a>>, HarnessError> {
    let mut out = Vec::new();
    for unit in project.units.iter().filter(|unit| !unit.packs.is_empty()) {
        for package in crate::verify::packages::unit_packages(root, unit)? {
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
    Ok(out)
}

/// The packs of the lock applied as `harness/project.toml` places them.
fn applications<'a>(
    root: &Path,
    project: &crate::config::project::Project,
    packs: &'a [Pack],
) -> Result<Vec<Application<'a>>, HarnessError> {
    let find = |name: &str| packs.iter().find(|pack| pack.meta.name == name);
    let base = Unit {
        name: project.project.name.clone(),
        path: ".".to_owned(),
    };
    let mut places: Vec<(&str, Unit)> = project
        .project
        .packs
        .iter()
        .filter(|name| *name != "core")
        .map(|name| (name.as_str(), base.clone()))
        .collect();
    for (unit, names) in pack_units(root, project)? {
        places.extend(names.iter().map(|name| (name.as_str(), unit.clone())));
    }
    places.push(("core", base));
    let gates = GatesFile::load(root).ok();
    Ok(places
        .into_iter()
        .filter_map(|(name, unit)| {
            find(name).map(|pack| Application {
                pack,
                new: is_strict(root, gates.as_ref(), pack, &unit),
                unit,
            })
        })
        .collect())
}

/// Whether `pack` gives `unit` its strict steps. A unit that has the pack keeps what it has,
/// so an upgrade never offers a project the relaxed steps of older code. Another gets the
/// strict ones when it holds no code of the language yet.
fn is_strict(root: &Path, gates: Option<&GatesFile>, pack: &Pack, unit: &Unit) -> bool {
    let text = |value: &toml::Value| value.as_str().map(str::to_owned);
    let waits: Vec<String> = [&pack.gates.fast, &pack.gates.full]
        .into_iter()
        .flatten()
        .filter(|step| {
            let uses = step.get("uses").and_then(toml::Value::as_array);
            uses.is_some_and(|uses| uses.iter().any(|entry| entry.as_str() == Some(NEW)))
        })
        .filter_map(|step| step.get("id").and_then(text))
        .map(|id| {
            if unit.is_root() {
                id
            } else {
                format!("{id}-{}", unit.name)
            }
        })
        .collect();
    let held = gates
        .into_iter()
        .flat_map(|gates| gates.fast.iter().chain(&gates.full))
        .find(|step| waits.contains(&step.id));
    held.map_or_else(
        || is_new(pack, &root.join(&unit.path)),
        |step| step.uses.is_empty(),
    )
}

/// The seed files the packs of the lock give.
fn seeds(
    root: &Path,
    source: &Source,
    lock: &Lock,
    projected: Option<&str>,
) -> Result<Merged, HarnessError> {
    use crate::config::project::{FILE, Project};
    let project = match projected {
        Some(text) => Project::parse(text, &root.join(FILE))?,
        None => Project::load(root)?,
    };
    let packs: Vec<Pack> = lock
        .packs
        .iter()
        .map(|name| pack::load(&source.packs(), name))
        .collect::<Result<_, _>>()?;
    let apps = applications(root, &project, &packs)?;
    merge_for(&apps, project.default_branch(), &project.harness.crate_dir)
}

/// Each seed file of `merged` with its text.
fn seed_files(merged: &Merged) -> [(&'static str, &str); 3] {
    [
        ("harness/gates.toml", &merged.gates),
        ("harness/quality.toml", &merged.quality),
        ("harness/tools.toml", &merged.tools),
    ]
}

/// The lock entry of the seed file at `path` that the packs give with the digest `sha256`.
fn seed_entry(path: &str, sha256: String) -> Entry {
    Entry {
        path: path.to_owned(),
        class: Class::Local,
        sha256,
        source: "packs".to_owned(),
    }
}

/// What an upgrade does with a file of settings whose defaults changed.
enum Put<'a> {
    /// Nobody edited the file: it takes the new text. The line says what that changes.
    Replace(&'a str, String),
    /// The file has edits: the new text goes into a copy of this name beside it.
    Copy(String, &'a str),
    /// The file already has the new text, so only the lock changes.
    LockOnly,
}

/// A changed default of a file of settings.
struct SeedChange<'a> {
    entry: Entry,
    put: Put<'a>,
}

impl<'a> SeedChange<'a> {
    fn copy(&self) -> Option<(&str, &'a str)> {
        match &self.put {
            Put::Copy(name, text) => Some((name, text)),
            Put::Replace(..) | Put::LockOnly => None,
        }
    }
}

/// Check the first conflict before applying the file plan. Each writer checks again.
fn check_copies(
    root: &Path,
    plan: &[Planned],
    defaults: &[SeedChange<'_>],
) -> Result<(), HarnessError> {
    for step in plan.iter().filter(|step| step.action == Action::SkipEdited) {
        if let Some(item) = &step.item
            && let files::Body::Bytes(bytes) = &item.body
        {
            let name = format!("{}{NEW_SUFFIX}", item.path);
            install::needs_copy(root, &name, bytes)?;
        }
    }
    for change in defaults {
        if let Some((name, text)) = change.copy() {
            install::needs_copy(root, name, text.as_bytes())?;
        }
    }
    Ok(())
}

impl SeedChange<'_> {
    fn preview(&self) -> String {
        match &self.put {
            Put::Replace(_, changes) => format!("upgrade: would update {changes}"),
            Put::Copy(name, _) => format!("upgrade: new pack defaults for {name}"),
            Put::LockOnly => format!(
                "upgrade: update the lock for {}. The local file already matches",
                self.entry.path
            ),
        }
    }

    fn apply(self, root: &Path, lock: &mut Lock) -> Result<Option<String>, HarnessError> {
        let line = match self.put {
            Put::Replace(text, changes) => {
                crate::sync::write_inside(root, &self.entry.path, text)?;
                Some(format!("upgrade: updated {changes}"))
            }
            Put::Copy(name, text) => {
                install::write_copy(root, &name, text.as_bytes())?;
                Some(format!(
                    "upgrade: the packs now give {name}; merge what you want into {}",
                    self.entry.path
                ))
            }
            Put::LockOnly => None,
        };
        lock.set(self.entry);
        Ok(line)
    }
}

const GATES: &str = "harness/gates.toml";
const QUALITY: &str = "harness/quality.toml";

/// Names the steps that the packs give now and the project does not have. Without this line nobody
/// sees that a new check waits in the copy.
fn new_steps(root: &Path, defaults: &[SeedChange<'_>]) -> Option<String> {
    let mut changes = defaults.iter();
    let gates = changes.find(|change| change.entry.path == GATES)?;
    let (copy, offered) = gates.copy()?;
    let own = step_ids(&std::fs::read_to_string(root.join(GATES)).ok()?)?;
    let new: Vec<String> = step_ids(offered)?.difference(&own).cloned().collect();
    if new.is_empty() {
        return None;
    }
    let rows = rows_copy(defaults, &new);
    let rows = rows.map_or_else(String::new, |file| format!(", and its rows from {file}"));
    Some(format!(
        "upgrade: your gates do not have the steps {}; to turn one on, copy it from {copy}{rows}",
        new.join(", ")
    ))
}

/// The copy of the quality file, when this upgrade writes one with a row of a step in `steps`.
fn rows_copy<'a>(defaults: &'a [SeedChange<'_>], steps: &[String]) -> Option<&'a str> {
    let mut changes = defaults.iter();
    let quality = changes.find(|change| change.entry.path == QUALITY)?;
    let (copy, offered) = quality.copy()?;
    let file = crate::config::quality::QualityFile::from_toml(offered).ok()?;
    let mut steps = steps.iter().map(|id| id.trim_end_matches(SCHEDULED));
    let has_row = steps.any(|id| file.rows.iter().any(|row| row.step == id));
    has_row.then_some(copy)
}

/// What stands after the ID of a scheduled step: a step of the same name can run in both tiers.
const SCHEDULED: &str = " (scheduled)";

/// The IDs of all steps in the text of a gates file. `None` when it is no such file.
fn step_ids(text: &str) -> Option<BTreeSet<String>> {
    let file = crate::config::gates::GatesFile::from_toml(text).ok()?;
    let steps = file.fast.into_iter().chain(file.full).map(|step| step.id);
    let scheduled = file.scheduled.into_iter();
    let scheduled = scheduled.map(|step| step.id + SCHEDULED);
    Some(steps.chain(scheduled).collect())
}

/// Compare pack defaults with the lock, including updates at the same version.
fn seed_changes<'a>(root: &Path, lock: &Lock, merged: &'a Merged) -> Vec<SeedChange<'a>> {
    let files = seed_files(merged);
    // A step, its row and its tool are in three files, so one edit keeps all three.
    let untouched = files.iter().all(|(path, _)| {
        let known = lock.entry(path).map(|entry| entry.sha256.as_str());
        known.is_some() && disk_digest(root, path).as_deref() == known
    });
    let mut changes = Vec::new();
    for (path, text) in files {
        let sha256 = digest(text.as_bytes());
        if lock.entry(path).is_some_and(|entry| entry.sha256 == sha256) {
            continue;
        }
        let put = if untouched {
            Put::Replace(text, replaced(root, path, text))
        } else if disk_digest(root, path).as_deref() == Some(&sha256) {
            Put::LockOnly
        } else {
            Put::Copy(format!("{path}{NEW_SUFFIX}"), text)
        };
        changes.push(SeedChange {
            entry: seed_entry(path, sha256),
            put,
        });
    }
    changes
}

/// Names the file at `path` that takes `text`, with the steps that come and go.
fn replaced(root: &Path, path: &str, text: &str) -> String {
    let mut parts = vec![format!("{path}, which nobody edited")];
    let old = std::fs::read_to_string(root.join(path)).unwrap_or_default();
    if path == GATES
        && let (Some(old), Some(new)) = (step_ids(&old), step_ids(text))
    {
        for (word, steps) in [
            ("new", new.difference(&old)),
            ("removed", old.difference(&new)),
        ] {
            let steps: Vec<&str> = steps.map(String::as_str).collect();
            if !steps.is_empty() {
                parts.push(format!("{word} steps: {}", steps.join(", ")));
            }
        }
    }
    parts.join("; ")
}

#[cfg(test)]
mod tests;
