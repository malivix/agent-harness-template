//! Keep dropped Markdown files that other project documents still need.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::{Action, Body, Planned};
use crate::checks::links;
use crate::exit::HarnessError;
use crate::markdown::{self, MdKind};
use crate::scaffold::{config, io_error, lock};
use crate::walk;

fn document(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

/// A redirected folder can point to an unrelated project file even inside the root.
/// Never read or remove a document through a folder link.
pub(super) fn checked_path(root: &Path, path: &str) -> Result<PathBuf, HarnessError> {
    let full = lock::checked_path(root, path)?;
    if document(path)
        && let Some(parent) = Path::new(path).parent()
    {
        let mut folder = root.to_path_buf();
        for part in parent.components() {
            folder.push(part);
            if folder.is_symlink() {
                return Err(config(
                    root.join(lock::FILE),
                    format!(
                        "Cannot upgrade {path}. The folder {} is a link.",
                        folder.display()
                    ),
                ));
            }
        }
    }
    Ok(full)
}

fn targets(path: &Path, bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut found = Vec::new();
    let mut lines = markdown::lines(&text).into_iter().peekable();
    while let Some(mut line) = lines.next() {
        if matches!(line.kind, MdKind::Code | MdKind::Blank) {
            continue;
        }
        // A link or reference can put its destination on the next line. That line
        // can start another link, so keep it for the next pass.
        let end = line.text.trim_end();
        if line.kind == MdKind::Prose
            && (end.ends_with("](") || end.ends_with("]:"))
            && let Some(next) = lines.peek()
            && next.kind == MdKind::Prose
        {
            line.text.push('\n');
            line.text.push_str(&next.text);
        }
        let mut entries = markdown::link_targets(&line.text);
        entries.extend(links::reference_target(&line.text));
        for target in entries {
            let part = target.split(['#', '?']).next().unwrap_or_default();
            if !part.starts_with("//")
                && !part.contains(':')
                && let Some(local) = links::resolve(path, part)
            {
                found.push(local);
            }
        }
    }
    found
}

/// Keeps what the remaining files need. A kept skill can hold a document with links, and a kept
/// document can link to a skill, so this repeats until it keeps nothing more.
pub(super) fn protect_all(
    root: &Path,
    steps: &mut [Planned],
    map: Option<&(PathBuf, String)>,
) -> Result<(), HarnessError> {
    let removals = |plan: &[Planned]| {
        let removed = plan.iter().filter(|step| step.action == Action::Remove);
        removed.count()
    };
    let mut before = usize::MAX;
    while removals(steps) < before {
        before = removals(steps);
        protect_skills(steps);
        protect(root, steps, map)?;
    }
    Ok(())
}

/// A dropped skill whose `SKILL.md` stays keeps every file of its folder, such as a script that
/// its text runs. It stays because the project edited it or because a document links to it.
fn protect_skills(steps: &mut [Planned]) {
    let folders: Vec<String> = steps
        .iter()
        .filter(|step| matches!(step.action, Action::LeaveEdited | Action::LeaveLinked))
        .filter_map(|step| step.path.strip_suffix("SKILL.md"))
        .filter(|folder| folder.ends_with('/'))
        .map(str::to_owned)
        .collect();
    for step in steps
        .iter_mut()
        .filter(|step| step.action == Action::Remove)
    {
        if folders.iter().any(|folder| step.path.starts_with(folder)) {
            step.action = Action::LeaveLinked;
        }
    }
}

/// Start with the documents that will remain, including those that left the lock in an
/// earlier upgrade. Only the walker and the plan can supply a file to read.
fn protect(
    root: &Path,
    steps: &mut [Planned],
    map: Option<&(PathBuf, String)>,
) -> Result<(), HarnessError> {
    let mut dropped: BTreeSet<PathBuf> = steps
        .iter()
        .filter(|step| step.action == Action::Remove && document(&step.path))
        .map(|step| PathBuf::from(&step.path))
        .collect();
    if dropped.is_empty() {
        return Ok(());
    }

    let mut pending: BTreeMap<PathBuf, Option<&[u8]>> =
        walk::files(root, &["**/*.md", "**/*.MD", "**/*.Md", "**/*.mD"])?
            .into_iter()
            .map(|path| (path, None))
            .collect();
    // Exclude the pending removals from the starting set. Only regular files can survive
    // through a link. A link cannot bring a symlink or a nested project into the search.
    dropped.retain(|path| pending.remove(path).is_some());
    for step in steps
        .iter()
        .filter(|step| matches!(step.action, Action::Add | Action::Update) && document(&step.path))
    {
        pending.remove(Path::new(&step.path));
        if let Some(Body::Bytes(bytes)) = step.item.as_ref().map(|item| &item.body) {
            pending.insert(PathBuf::from(&step.path), Some(bytes));
        }
    }
    if let Some((path, text)) = map {
        pending.insert(path.clone(), Some(text.as_bytes()));
    }

    let mut linked = BTreeSet::new();
    while !dropped.is_empty()
        && let Some((path, planned)) = pending.pop_last()
    {
        let disk;
        let bytes = if let Some(bytes) = planned {
            bytes
        } else {
            let full = root.join(&path);
            disk = std::fs::read(&full).map_err(|error| io_error(&full, &error))?;
            &disk
        };
        for target in targets(&path, bytes) {
            // Take a file only once, including when a chain of links forms a cycle.
            if let Some(next) = dropped.take(Path::new(&target)) {
                linked.insert(next.clone());
                pending.insert(next, None);
            }
        }
    }
    for step in steps {
        if linked.contains(Path::new(&step.path)) {
            step.action = Action::LeaveLinked;
        }
    }
    Ok(())
}
