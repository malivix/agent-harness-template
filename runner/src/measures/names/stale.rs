//! Code names that disappeared while instructions still refer to them.

use std::collections::HashSet;
use std::path::Path;

use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Finding, LineRange, Place, Reason};
use crate::engine::facts::{RowRef, SideSet};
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

/// Only an unambiguous declaration outside a function proves a lost name.
fn unique((rows, base): (&[RowRef], &Project)) -> bool {
    let [row] = rows else { return false };
    base.item(*row).is_some_and(|item| !item.is_local)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let head = view.head();
    let uses = head.uses(work)?;
    let bases = view.bases()?;
    let old = bases
        .iter()
        .map(|base| base.uses(work))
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
                if !seen.insert(id) || !uses.declarations(id).is_empty() {
                    continue;
                }
                let declarations = old.iter().map(|index| index.declarations(id));
                if declarations.clone().all(<[_]>::is_empty) {
                    continue;
                }
                let place = Place::lines(&doc.path, lines).named(name);
                let known = declarations.zip(bases).all(unique);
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
