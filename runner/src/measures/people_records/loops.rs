//! A repeated state can be a deliberate undo. Ask only about a comparable failing test.
use super::{Answers, MeasureId, View, session};
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::{ChangeStatus, SideSet};
use crate::ledger::work::FileHistory;
use crate::sha256;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("right-code-lost");

fn repeated(history: &FileHistory, current: &str) -> Option<bool> {
    let mut samples = BTreeMap::new();
    for (at, digest, context, result) in &history.runs {
        if context.trim().is_empty()
            || !super::digest(digest)
            || !matches!(result.as_str(), "pass" | "assertion")
            || samples.insert(*at, (digest, context, result)).is_some()
        {
            return None;
        }
    }
    let (_, (last, environment, end)) = samples.pop_last()?;
    if samples.is_empty()
        || last != current
        || samples.values().any(|(_, env, _)| *env != environment)
    {
        return None;
    }
    let mut seen = false;
    let mut changed = false;
    let mut passed = false;
    for (state, _, result) in samples.into_values() {
        changed |= seen && state != last;
        seen |= state == last;
        passed |= result == "pass";
    }
    Some(changed && passed && end == "assertion")
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let session = session(view)?;
    if session.files.is_empty() {
        return Err(Reason::NotRecorded);
    }
    view.work().draw(view.sources().files.len() as u64)?;
    if view.bases()?.len() != 1 {
        return Err(Reason::NoMergeBase);
    }
    let indexed = view.indexed_files(SideSet::HEAD);
    let mut compared = HashSet::new();
    let mut states = HashMap::new();
    let mut asked = HashSet::new();
    for group in &session.files {
        view.work().draw(1 + group.runs.len() as u64)?;
        let path = Path::new(&group.file);
        if group.step.trim().is_empty()
            || group.id.trim().is_empty()
            || !compared.insert((path, &group.step, &group.id))
        {
            return Err(Reason::NotRecorded);
        }
        let (_, file) = indexed.get(path).ok_or(Reason::NotRecorded)?;
        let change = crate::measures::changed::change_of(view.sources(), path);
        if file.hidden
            || !change.is_some_and(|own| {
                matches!(own.status, ChangeStatus::Added | ChangeStatus::Modified)
            })
        {
            return Err(Reason::NotRecorded);
        }
        let state = match states.entry(path) {
            std::collections::hash_map::Entry::Vacant(free) => {
                free.insert(sha256::hex(view.read_text(file)?.as_bytes()))
            }
            std::collections::hash_map::Entry::Occupied(full) => full.into_mut(),
        };
        let place = Place {
            path: Some(std::sync::Arc::clone(&file.path)),
            ..Place::project()
        }
        .named("repeated state");
        out.looked(ROW, 1);
        let question = "This file returned to an earlier state. A test that passed now fails. Was the return intended?";
        match repeated(group, state) {
            Some(true) if asked.insert(path) => out.finding(ROW, super::current(place, question)),
            None => out.unresolved_item(ROW, place.gap(Reason::NotRecorded)),
            Some(_) => (),
        }
    }
    Ok(())
}
