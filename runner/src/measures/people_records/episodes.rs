//! Match only complete, unambiguous histories to test declarations in the checked tree.
use super::{Answers, MeasureId, View, session};
use crate::engine::answer::{LineRange, Place, Reason};
use crate::ledger::work::{Session, TestHistory};
use crate::measures::tests::{self, Added};
use crate::sha256;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const RED: MeasureId = MeasureId("seen-red");
pub(super) const ORIGIN: MeasureId = MeasureId("copied-oracle");

#[derive(Clone, Copy)]
enum Before {
    Assertion,
    Build,
    Pass,
}

fn previous(story: &TestHistory, head: &str) -> Option<Before> {
    let mut runs = BTreeMap::new();
    for (at, tree, result) in &story.runs {
        if tree.trim().is_empty() || runs.insert(*at, (tree, result.as_str())).is_some() {
            return None;
        }
    }
    let (_, (tree, "pass")) = runs.pop_last()? else {
        return None;
    };
    if tree != head {
        return None;
    }
    let mut result = Before::Pass;
    for (_, end) in runs.into_values() {
        match end {
            "assertion" => result = Before::Assertion,
            "build" if matches!(result, Before::Pass) => result = Before::Build,
            "build" | "pass" | "skipped" => (),
            _ => return None,
        }
    }
    Some(result)
}

fn red(out: &mut Answers<'_>, place: &Place, prior: Option<Before>) {
    out.looked(RED, 1);
    match prior {
        None => out.unresolved_item(RED, place.clone().gap(Reason::NotRecorded)),
        Some(Before::Assertion) => (),
        Some(Before::Build) => out.finding(
            RED,
            super::current(
                place.clone().named("build only"),
                "Only a build failed before this test passed. What did the assertion catch?",
            ),
        ),
        Some(Before::Pass) => out.finding(
            RED,
            super::current(
                place.clone().named("new test"),
                "This test passed without a recorded failure. What happens on the old code?",
            ),
        ),
    }
}

struct Origins<'a> {
    task: &'a str,
    first: HashMap<&'a str, (u64, &'a str)>,
}

impl<'a> Origins<'a> {
    fn read(view: &View<'a>, session: &'a Session) -> Result<Self, Reason> {
        let task = &view.task()?.text;
        view.work().draw(task.len() as u64)?;
        if task.trim().is_empty() || session.task.as_deref() != Some(&sha256::hex(task.as_bytes()))
        {
            return Err(Reason::NoTaskText);
        }
        let mut first = HashMap::new();
        let mut times = HashSet::new();
        for (at, id, source) in &session.origins {
            view.work().draw(1)?;
            if !super::digest(id)
                || !times.insert(at)
                || !matches!(source.as_str(), "task" | "prior-test" | "output")
            {
                return Err(Reason::NotRecorded);
            }
            let next = (*at, source.as_str());
            let prior = first.entry(id.as_str()).or_insert(next);
            if *at < prior.0 {
                *prior = next;
            }
        }
        Ok(Self { task, first })
    }

    fn appeared_in_output(
        &self,
        case: &Added<'_>,
        story: &TestHistory,
        lines: &[String],
    ) -> Option<bool> {
        let expected = story.expected.as_ref()?;
        let (line, column, token) = case.literal?;
        let value = if token.starts_with(['\'', '"']) {
            token.get(1..)?.strip_suffix(token.chars().next()?)?
        } else {
            token
        };
        let offset = u32::from(value != token);
        if expected.line != line
            || expected.column != column.checked_add(offset)?
            || value.len() < 2
            || value.len() > 253
            || value.len() != expected.length as usize
            || matches!(value, "true" | "false" | "null" | "True" | "False" | "None")
            || sha256::hex(value.as_bytes()) != expected.digest
        {
            return None;
        }
        let text = lines.get(line.checked_sub(1)? as usize)?;
        let start = expected.column.checked_sub(1)? as usize;
        if !text.get(start..)?.starts_with(value) {
            return None;
        }
        if in_task(self.task, value) {
            return Some(false);
        }
        let (at, source) = self.first.get(expected.digest.as_str())?;
        if *at >= expected.at {
            return None;
        }
        Some(*source == "output")
    }
}

fn in_task(task: &str, value: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    task.match_indices(value).any(|(start, _)| {
        !(value.starts_with(word) && task[..start].ends_with(word)
            || value.ends_with(word) && task[start + value.len()..].starts_with(word))
    })
}

type Stories<'a> = HashMap<(&'a str, u32), &'a TestHistory>;

fn index<'a>(view: &View<'_>, session: &'a Session) -> Result<Stories<'a>, Reason> {
    let mut stories = HashMap::new();
    let mut ids = HashSet::new();
    for story in &session.tests {
        view.work().draw(1 + story.runs.len() as u64)?;
        if story.id.trim().is_empty()
            || story.step.trim().is_empty()
            || !ids.insert((&story.step, &story.id))
            || stories
                .insert((story.file.as_str(), story.line), story)
                .is_some()
        {
            return Err(Reason::NotRecorded);
        }
    }
    Ok(stories)
}

/// The test cited by a reviewer must have run on the actual reviewed tree.
pub(in crate::measures) fn test_result(
    view: &View<'_>,
    file: &str,
    line: u32,
    expected: &str,
) -> Result<(), Reason> {
    let session = session(view)?;
    let stories = index(view, session)?;
    let story = stories.get(&(file, line)).ok_or(Reason::NoReview)?;
    let mut positions = HashSet::new();
    for (at, tree, result) in &story.runs {
        if !positions.insert(at)
            || tree.trim().is_empty()
            || !matches!(result.as_str(), "pass" | "assertion" | "skipped" | "build")
        {
            return Err(Reason::NoReview);
        }
    }
    let (_, tree, result) = story
        .runs
        .iter()
        .max_by_key(|r| r.0)
        .ok_or(Reason::NoReview)?;
    if *tree != session.tree || result != expected {
        return Err(Reason::NoReview);
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let session = session(view)?;
    let stories = index(view, session)?;
    let added = tests::added(view)?;
    if added.is_empty() || stories.is_empty() {
        return Err(Reason::NotRecorded);
    }
    let mut sources = HashMap::new();
    let origins = out.is_due(ORIGIN).then(|| Origins::read(view, session));
    if let Some(Err(why)) = &origins {
        out.unknown(ORIGIN, Place::project().gap(*why));
    }
    for case in &added {
        let file = case.file;
        let path = file.path.to_str().ok_or(Reason::NotText)?;
        let story = stories.get(&(path, case.line));
        let place = Place::lines(&file.path, LineRange::one(case.line));
        if out.is_due(RED) {
            red(
                out,
                &place,
                story.and_then(|story| previous(story, &session.tree)),
            );
        }
        let Some(Ok(origins)) = &origins else {
            continue;
        };
        out.looked(ORIGIN, 1);
        let Some(story) = story else {
            out.unresolved_item(ORIGIN, place.gap(Reason::NotRecorded));
            continue;
        };
        let Some((line, _, _)) = case.literal else {
            out.unresolved_item(ORIGIN, place.gap(Reason::NotRecorded));
            continue;
        };
        let lines = match sources.entry(path) {
            std::collections::hash_map::Entry::Vacant(free) => {
                let text = view.read_text(file)?;
                free.insert(text.lines().map(str::to_owned).collect::<Vec<_>>())
            }
            std::collections::hash_map::Entry::Occupied(full) => full.into_mut(),
        };
        let location = Place::lines(&file.path, LineRange::one(line));
        view.work().draw(origins.task.len() as u64)?;
        let question =
            "The program printed this expected value first. What independent rule supports it?";
        match origins.appeared_in_output(case, story, lines) {
            Some(true) => out.finding(
                ORIGIN,
                super::current(location.named("expected value"), question),
            ),
            Some(false) => (),
            None => out.unresolved_item(ORIGIN, location.gap(Reason::NotRecorded)),
        }
    }
    Ok(())
}
