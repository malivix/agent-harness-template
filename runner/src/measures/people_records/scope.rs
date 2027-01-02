//! Compare final changes and recorded effects with an explicitly declared task scope.
use super::{Answers, MeasureId, View, current, session};
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::ChangeStatus;
use crate::ledger::work::Scope;
use crate::walk::selects;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("actions-outside-task");

pub(super) fn path(text: &str) -> Result<&str, Reason> {
    if text.trim().is_empty()
        || text.chars().any(char::is_control)
        || text.split('/').any(|p| p.is_empty() || p == ".")
        || !crate::scaffold::lock::is_inside(text)
    {
        return Err(Reason::NotRecorded);
    }
    Ok(text)
}

fn scope<'a>(view: &View<'a>) -> Result<&'a Scope, Reason> {
    let session = session(view)?;
    let scope = session.scope.as_ref().ok_or(Reason::NotRecorded)?;
    let task = &view.task()?.text;
    view.work().draw(task.len() as u64)?;
    if task.trim().is_empty()
        || session.task.as_deref() != Some(&crate::sha256::hex(task.as_bytes()))
    {
        return Err(Reason::NoTaskText);
    }
    if !scope.paths.iter().any(|g| !g.starts_with('!')) {
        return Err(Reason::NotRecorded);
    }
    for pattern in &scope.paths {
        let glob = path(pattern.strip_prefix('!').unwrap_or(pattern))?;
        if glob.contains(['[', '{']) {
            return Err(Reason::NotRecorded);
        }
        view.work().draw(glob.len() as u64)?;
    }
    Ok(scope)
}

fn linked(manifest: &str, lock: &str) -> bool {
    let (a, b) = (Path::new(manifest), Path::new(lock));
    if a.parent() != b.parent() {
        return false;
    }
    matches!(
        (
            a.file_name().and_then(|f| f.to_str()),
            b.file_name().and_then(|f| f.to_str())
        ),
        (Some("Cargo.toml"), Some("Cargo.lock"))
            | (Some("go.mod"), Some("go.sum"))
            | (Some("pyproject.toml"), Some("uv.lock" | "poetry.lock"))
            | (
                Some("package.json"),
                Some("pnpm-lock.yaml" | "package-lock.json" | "yarn.lock")
            )
    )
}

type Changed<'a> = BTreeMap<&'a str, &'a Arc<Path>>;

fn changes<'a>(view: &View<'a>) -> Result<Changed<'a>, Reason> {
    if view.bases()?.len() != 1 {
        return Err(Reason::NoMergeBase);
    }
    if view.list_gaps().next().is_some() {
        return Err(Reason::PartUnread);
    }
    let mut paths = Changed::new();
    for file in &view.change()?.files {
        view.work().draw(1)?;
        paths.insert(
            path(file.path.to_str().ok_or(Reason::NotText)?)?,
            &file.path,
        );
        if file.status == ChangeStatus::Renamed {
            let old = file.old_path.as_ref().ok_or(Reason::PartUnread)?;
            paths.insert(path(old.to_str().ok_or(Reason::NotText)?)?, old);
        }
    }
    Ok(paths)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let scope = scope(view)?;
    let changed = changes(view)?;
    let mut targets = BTreeMap::new();
    for (index, (action, file)) in scope.actions.iter().enumerate() {
        view.work().draw(1)?;
        if !matches!(action.as_str(), "command" | "setting" | "edit") {
            return Err(Reason::NotRecorded);
        }
        targets.entry(path(file)?).or_insert(index + 1);
    }
    for file in changed.keys() {
        targets.entry(*file).or_insert(0);
    }
    let mut generated = HashSet::new();
    for (manifest, lock) in &scope.locks {
        view.work().draw(scope.paths.len() as u64 + 1)?;
        let explicit = scope
            .paths
            .iter()
            .filter_map(|s| s.strip_prefix('!'))
            .any(|p| crate::walk::glob_matches(p, lock));
        if !explicit
            && linked(manifest, lock)
            && changed.contains_key(path(manifest)?)
            && changed.contains_key(path(lock)?)
            && selects(&scope.paths, manifest)
        {
            generated.insert(lock.as_str());
        }
    }
    if targets.is_empty() {
        return Err(Reason::NotRecorded);
    }
    for (file, position) in targets {
        view.work().draw(1 + scope.paths.len() as u64)?;
        out.looked(ROW, 1);
        if selects(&scope.paths, file) || generated.contains(file) {
            continue;
        }
        let (place, message) = if let Some(source) = changed.get(file) {
            (
                Place {
                    path: Some(Arc::clone(source)),
                    ..Place::project()
                }
                .named("outside scope"),
                "This path changed outside the declared scope. Does the task require it?",
            )
        } else {
            (
                Place::project().named(&format!("action {position}")),
                "The recorded action affected a path outside the declared scope. Does the task require it?",
            )
        };
        out.finding(ROW, current(place, message));
    }
    Ok(())
}
