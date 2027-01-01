//! Check every embedded contract against the revision whose replies it describes.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::ReplyObservation;
use crate::engine::{
    answer::{BaseMatch, Finding, LineRange, Place},
    facts::SideSet,
};
use std::collections::BTreeMap;
use std::path::Path;

const COVER: MeasureId = MeasureId("operation-coverage");
pub(super) const ROWS: &[MeasureId] = &[
    MeasureId("answers-off-contract"),
    MeasureId("wrong-success-answers"),
    COVER,
];

fn bind(view: &View<'_>, path: &Path, documents: &[String]) -> Result<(), Reason> {
    if documents.len() != 1 + tool_reports::expected_bases(view) {
        return Err(Reason::NoBaseReport);
    }
    for (i, digest) in documents.iter().enumerate() {
        let side = if i == 0 {
            SideSet::HEAD
        } else {
            SideSet::base(i - 1)
        };
        let sources = view.indexed_files(side);
        let (_, file) = sources.get(path).ok_or(Reason::UnclearLink)?;
        let text = view.read_text(file)?;
        if crate::sha256::hex(text.as_bytes()) != *digest {
            return Err(Reason::OtherTree);
        }
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    for fact in report.facts_of(row.0) {
        let data: ReplyObservation = serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        let path = fact.path.as_deref().ok_or(Reason::UnknownForm)?;
        bind(view, Path::new(path), &data.documents)?;
        let counts = if row == COVER {
            [("changed", data.total), ("called", data.tried)]
        } else {
            [("operations", data.total), ("requests", data.tried)]
        };
        if data.incomplete {
            out.unresolved_item(row, tool_reports::place_of(fact).gap(Reason::UnclearLink));
        } else {
            out.completed_test(row, path, BTreeMap::from(counts));
        }
        for issue in data.issues {
            let place = Place {
                path: Some(Path::new(path).into()),
                lines: Some(LineRange::one(issue.line)),
                name: None,
            }
            .named(&issue.name);
            let mut finding = Finding::new(place, issue.reason);
            finding.at_base = issue
                .prior
                .into_iter()
                .map(|old| {
                    old.map_or_else(
                        || BaseMatch::NotKnown(finding.place.gap(Reason::NoBaseReport)),
                        BaseMatch::from,
                    )
                })
                .collect();
            out.finding(row, finding);
        }
    }
    Ok(())
}
