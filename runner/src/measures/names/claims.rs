//! A name promised by the message but absent from the whole change.

use crate::engine::Project;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::engine::answer::{BaseMatch, Finding, LineRange, Place, Reason};
use crate::engine::facts::{SideSet, SourceFile};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("claims-without-change");

/// Look for the object of a change verb. Stop at an explanation or a sentence
/// boundary. Never copy a message into a finding.
fn objects(message: &str) -> impl Iterator<Item = &str> {
    message.lines().flat_map(|line| {
        let mut claiming = false;
        let mut negative = false;
        line.split_whitespace().filter_map(move |word| {
            let text = word.trim_matches(['`', '\'', '"', ':', ',', ';', '.', '!']);
            let lower = text.to_ascii_lowercase();
            let object = match lower.as_str() {
                "not" | "never" | "don't" | "didn't" | "without" => {
                    negative = true;
                    claiming = false;
                    None
                }
                "by" | "used" | "because" | "for" | "since" | "why" | "so" | "when" | "where"
                | "as" | "from" | "via" | "in" | "with" => {
                    claiming = false;
                    None
                }
                "add" | "added" | "adds" | "change" | "changed" | "changes" | "delete"
                | "deleted" | "deletes" | "drop" | "dropped" | "drops" | "fix" | "fixed"
                | "fixes" | "move" | "moved" | "moves" | "remove" | "removed" | "removes"
                | "rename" | "renamed" | "renames" | "replace" | "replaced" | "replaces"
                | "update" | "updated" | "updates" | "rewrite" | "rewrote" | "refactor"
                | "refactored" => {
                    claiming = !negative && !word.ends_with(':');
                    None
                }
                _ if claiming => Some(text.trim_end_matches("()")),
                _ => None,
            };
            if word.ends_with(['.', ';', '!']) {
                claiming = false;
                negative = false;
            }
            object
        })
    })
}

fn identifier(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Mark just the few names from the message. Keep no copy of the diff.
fn discount(
    view: &View<'_>,
    file: &SourceFile,
    ranges: &[LineRange],
    bytes: &mut Vec<u8>,
    wanted: &mut HashSet<&str>,
) -> Result<(), Reason> {
    if ranges.is_empty() || wanted.is_empty() {
        return Ok(());
    }
    view.bytes().read(file, bytes)?;
    let text = std::str::from_utf8(bytes).map_err(|_encoding| Reason::NotText)?;
    let mut ranges = ranges.iter().peekable();
    for (number, line) in (1..).zip(text.lines()) {
        view.work().draw(1)?;
        ranges.by_ref().next_if(|range| range.last < number);
        let Some(range) = ranges.peek() else { break };
        if number >= range.first {
            let paths = line.split(|c| !(identifier(c) || matches!(c, '/' | '.' | '-')));
            for word in line.split(|c| !identifier(c)).chain(paths) {
                view.work().draw(1)?;
                wanted.remove(word);
            }
        }
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let change = view.change()?;
    let work = view.work();
    let mut wanted = HashSet::new();
    out.looked(ROW, 0);
    for commit in &change.commits {
        work.draw(1 + commit.message.len() as u64 / 8)?;
        out.looked(ROW, 1);
        wanted.extend(objects(&commit.message));
    }
    if wanted.is_empty() {
        return Ok(());
    }
    let [base] = view.bases()? else {
        return Err(Reason::TooManyBases);
    };
    let mut now = HashMap::new();
    let mut then = HashMap::new();
    for file in &change.files {
        work.draw(1)?;
        now.insert(&*file.path, &*file.added);
        then.insert(
            file.old_path.as_deref().unwrap_or(&file.path),
            &*file.removed,
        );
    }
    let mut found = BTreeMap::new();
    let mut bytes = Vec::new();
    for file in &view.sources().files {
        work.draw(1)?;
        let path: &Path = &file.path;
        let lines = if file.side.has(SideSet::HEAD) {
            now.get(path)
        } else {
            then.get(path)
        };
        if let Some(lines) = lines {
            discount(view, file, lines, &mut bytes, &mut wanted)?;
        } else if file.class.may_get_finding()
            && let Some(name) = path.to_str()
            && wanted.contains(name)
        {
            found.insert(
                name,
                Some(Place {
                    path: Some(Arc::clone(&file.path)),
                    ..Place::project()
                }),
            );
        }
    }
    declarations(view, base, &then, &mut wanted, &mut found)?;
    declarations(view, view.head(), &now, &mut wanted, &mut found)?;
    for (name, place) in found {
        work.draw(1)?;
        if !wanted.contains(name) {
            continue;
        }
        let Some(place) = place else {
            out.unknown(ROW, Place::project().gap(Reason::UnclearLink));
            continue;
        };
        let mut finding = Finding::new(
            place,
            format!("the message names `{name}`, but the diff shows no matching edit"),
        );
        finding.at_base = vec![BaseMatch::NotThere];
        out.finding(ROW, finding);
    }
    Ok(())
}

fn declarations<'a>(
    view: &View<'a>,
    project: &'a Project,
    edits: &HashMap<&Path, &[LineRange]>,
    wanted: &mut HashSet<&str>,
    found: &mut BTreeMap<&'a str, Option<Place>>,
) -> Result<(), Reason> {
    let work = view.work();

    let mut seen = HashSet::new();
    for record in project.records() {
        work.draw(1)?;
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if let Some(lines) = edits.get(&*file.path) {
            for function in &record.functions {
                work.draw(1)?;
                let first = lines.partition_point(|range| range.last < function.lines.first);
                if lines
                    .get(first)
                    .is_some_and(|range| range.touches(function.lines))
                {
                    wanted.remove(project.name(function.name));
                }
            }
        }
        for item in &record.items {
            work.draw(1)?;
            let name = project.name(item.name);
            if item.is_local || !wanted.contains(name) || !file.class.may_get_finding() {
                continue;
            }
            if seen.insert(name) {
                found
                    .entry(name)
                    .or_insert_with(|| Some(Place::lines(&file.path, item.lines).named(name)));
            } else {
                found.insert(name, None);
            }
        }
    }
    Ok(())
}
