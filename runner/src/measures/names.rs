//! Names and references that a change can leave behind.

mod claims;
mod definitions;
mod documents;
mod interface;
mod mentions;
mod migration;
mod reach;
mod removal;
mod stale;
pub(super) use stale::historical;
mod visibility;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{FileRecord, Import, PathClass, SourceFile};
use crate::engine::{Project, UnresolvedImport, Work};

/// The unit.
pub(super) const UNIT: Names = Names;

/// Compares the names on each side of the change.
#[derive(Clone, Copy, Debug)]
pub(super) struct Names;

type Answer = fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>;

const ROWS: &[(MeasureId, Answer)] = &[
    (claims::ROW, claims::answer),
    (definitions::ROW, definitions::answer),
    (documents::ROW, documents::answer),
    (interface::ROW, interface::answer),
    (migration::ROW, migration::answer),
    (removal::ROW, removal::answer),
    (stale::ROW, stale::answer),
];

impl Unit for Names {
    fn name(&self) -> UnitName {
        UnitName("names")
    }

    fn builds(&self, row: MeasureId) -> bool {
        reach::ROWS.contains(&row)
            || visibility::ROWS.contains(&row)
            || ROWS.iter().any(|&(id, _)| id == row)
    }

    fn read(
        &self,
        file: &crate::engine::facts::FileText<'_>,
        notes: &mut crate::engine::Notes<'_>,
    ) -> Result<(), Reason> {
        definitions::note(file, notes)?;
        reach::note(file, notes)?;
        removal::note(file, notes)?;
        interface::note(file, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &(row, answer) in ROWS {
            if out.is_due(row)
                && let Err(reason) = answer(view, out)
            {
                out.unknown(row, Gap::whole(reason));
            }
        }
        let groups: [(_, Answer); 2] = [
            (reach::ROWS, reach::answer),
            (visibility::ROWS, visibility::answer),
        ];
        for (rows, answer) in groups {
            if rows.iter().any(|&row| out.is_due(row))
                && let Err(reason) = answer(view, out)
            {
                for row in rows {
                    out.unknown(row, Gap::whole(reason));
                }
            }
        }
        Ok(())
    }
}

fn unresolved<'a>(
    project: &'a Project,
    work: &Work,
    edge: &UnresolvedImport,
) -> Result<(&'a FileRecord, &'a Import), Reason> {
    work.draw(1)?;
    let record = project.record(edge.from).ok_or(Reason::PartUnread)?;
    let import = record
        .imports
        .get(edge.import as usize)
        .ok_or(Reason::PartUnread)?;
    Ok((record, import))
}

fn product<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    row: MeasureId,
    record: &FileRecord,
) -> Result<Option<&'a SourceFile>, Reason> {
    let Some(file) = product_file(view, record)? else {
        return Ok(None);
    };
    if !out.reads(row, record.language) {
        return Ok(None);
    }
    out.looked(row, 1);
    Ok(Some(file))
}

fn product_file<'a>(
    view: &View<'a>,
    record: &FileRecord,
) -> Result<Option<&'a SourceFile>, Reason> {
    view.work().draw(1)?;
    let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
    Ok((file.class == PathClass::Product).then_some(file))
}

/// Only facts about items an adapter finished can corroborate a source finding.
fn completed<'a>(
    view: &View<'a>,
    adapter: &str,
    row: &'static str,
) -> Result<Vec<&'a crate::adapters::EvidenceFact>, Reason> {
    let Some(report) = view.optional_evidence(adapter)? else {
        return Ok(Vec::new());
    };
    let Some(done) = report.done.get(row) else {
        return Ok(Vec::new());
    };
    view.work().draw((done.len() + report.facts.len()) as u64)?;
    let done: std::collections::HashSet<_> = done.iter().collect();
    Ok(report
        .facts_of(row)
        .filter(|fact| done.contains(&fact.item))
        .collect())
}

#[cfg(test)]
mod tests;
