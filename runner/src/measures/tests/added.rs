//! Source anchors for the optional test histories. Keep names and bodies out of the report.
use super::{View, facts, reader::Role};
use crate::engine::answer::Reason;
use crate::engine::facts::{LiteralUse, SourceFile};
use crate::measures::changed::{change_of, moves};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// A new test and its sole expected literal, if unambiguous.
pub(in crate::measures) struct Added<'a> {
    pub(in crate::measures) file: &'a SourceFile,
    pub(in crate::measures) line: u32,
    pub(in crate::measures) literal: Option<(u32, &'a str)>,
}

pub(in crate::measures) fn added<'a>(view: &View<'a>) -> Result<Vec<Added<'a>>, Reason> {
    let [base] = view.bases()? else {
        return Err(Reason::NoMergeBase);
    };
    if !view.all_files_available() {
        return Err(Reason::PartUnread);
    }
    view.change()?;
    let renamed: HashMap<&Path, &Path> = moves(view.sources())
        .map(|(old, new)| (old, new.as_ref()))
        .collect();
    let mut keys = HashSet::new();
    let mut bodies = HashSet::new();
    for before in facts::files(view, base.records())?
        .into_iter()
        .filter(|file| file.is_whole)
    {
        let path = renamed
            .get(before.file.path.as_ref())
            .copied()
            .unwrap_or(&before.file.path);
        for case in before.blocks.iter().filter(|case| case.role == Role::Test) {
            keys.insert((path, base.name(case.name)));
            bodies.extend(case.body());
        }
    }
    let head = view.head();
    let mut found = Vec::new();
    for now in facts::files(view, head.records())?
        .into_iter()
        .filter(|file| file.is_whole)
    {
        let file = now.file;
        if file.hidden
            || !file.class.may_get_finding()
            || change_of(view.sources(), &file.path).is_none()
        {
            continue;
        }
        let record = head.record(now.id).ok_or(Reason::PartUnread)?;
        if !record.gaps.is_empty() {
            return Err(Reason::PartUnread);
        }
        let mut literals = HashMap::new();
        view.work().draw(record.literals.len() as u64)?;
        for literal in &record.literals {
            if matches!(literal.usage, LiteralUse::Expected | LiteralUse::Compared) {
                let text = head.name(literal.text);
                literals
                    .entry(literal.line)
                    .and_modify(|saved| *saved = None)
                    .or_insert(Some(text));
            }
        }
        let mut lines = HashSet::new();
        for case in now.blocks.iter().filter(|case| case.role == Role::Test) {
            if keys.contains(&(file.path.as_ref(), head.name(case.name)))
                || case.body().is_some_and(|body| bodies.contains(&body))
            {
                continue;
            }
            if !lines.insert(case.line) {
                return Err(Reason::PartUnread);
            }
            let literal = case
                .of(facts::CHECK)
                .next()
                .filter(|_| case.checks == 1)
                .and_then(|check| Some((check.line, (*literals.get(&check.line)?)?)));
            found.push(Added {
                file,
                line: case.line,
                literal,
            });
        }
    }
    Ok(found)
}
