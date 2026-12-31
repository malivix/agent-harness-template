//! Code names that disappeared while instructions still refer to them.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::engine::answer::{BaseMatch, Finding, LineRange, Place, Reason};
use crate::engine::facts::{NameId, SideSet};
use crate::engine::{Project, Work};
use crate::markdown;
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("stale-names-in-documents");

/// A release note can name what went away.
fn historical(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|part| part.to_str())
        .unwrap_or_default();
    ["changelog", "changes", "history", "release-notes"]
        .iter()
        .any(|name| stem.eq_ignore_ascii_case(name))
}

/// A code word has no call site. Count its declarations directly, so an unrelated
/// unresolved call cannot hide a missing name. None means there is no declaration,
/// false means more than one declaration could be meant.
fn declarations(project: &Project, work: &Work) -> Result<HashMap<NameId, bool>, Reason> {
    let mut names = HashMap::new();
    for file in project.records() {
        work.draw(1)?;
        for item in &file.items {
            work.draw(1)?;
            if !item.is_local {
                names
                    .entry(item.name)
                    .and_modify(|only| *only = false)
                    .or_insert(true);
            }
        }
    }
    Ok(names)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let head = view.head();
    let current = declarations(head, work)?;
    let bases = view.bases()?;
    let old = bases
        .iter()
        .map(|base| declarations(base, work))
        .collect::<Result<Vec<_>, _>>()?;
    let mut own = HashSet::new();
    for file in &view.sources().files {
        work.draw(1)?;
        if file.side.has(SideSet::HEAD) && file.class.may_get_finding() {
            own.insert(&*file.path);
        }
    }
    out.looked(ROW, 0);
    for doc in &view.formats()?.documents {
        work.draw(1)?;
        if !own.contains(&*doc.path) || historical(&doc.path) {
            continue;
        }
        out.looked(ROW, 1);
        let headings = doc
            .headings
            .iter()
            .map(|h| (h.text.as_str(), LineRange::one(h.line)));
        let paragraphs = doc.paragraphs.iter().map(|p| (p.text.as_str(), p.lines));
        for (text, lines) in headings.chain(paragraphs) {
            work.draw(1)?;
            let mut seen = HashSet::new();
            for span in markdown::code_spans(text) {
                work.draw(1)?;
                let name = span.strip_suffix("()").unwrap_or(&span);
                let Some(id) = head.find(name) else { continue };
                if !seen.insert(id) || current.contains_key(&id) {
                    continue;
                }
                let mut earlier = old.iter().map(|index| index.get(&id));
                if earlier.clone().all(|entry| entry.is_none()) {
                    continue;
                }
                let place = Place::lines(&doc.path, lines).named(name);
                let known = earlier.all(|entry| entry == Some(&true));
                if !known {
                    out.unknown(ROW, place.gap(Reason::UnclearLink));
                    continue;
                }
                let mut finding =
                    Finding::new(place, format!("the project no longer declares `{name}`"));
                finding.at_base = vec![BaseMatch::NotThere; bases.len()];
                out.finding(ROW, finding);
            }
        }
    }
    Ok(())
}
