//! Report each query pattern once with its frequency and first statement.

use std::collections::{BTreeMap, HashSet};

use super::{Answers, Finding, MeasureId, Reason, SideSet, View, is_sql};
use crate::engine::answer::Place;
use crate::formats::query_patterns;

pub(super) const ROW: MeasureId = MeasureId("sql-smells");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let formats = view.formats()?;
    let mut files = HashSet::new();
    view.work().draw(
        (view.sources().files.len() + formats.statements.len() + formats.gaps.len()) as u64,
    )?;
    for (id, file) in view.sources().numbered() {
        if file.side.has(SideSet::HEAD) && file.class.may_get_finding() && is_sql(&file.path) {
            files.insert(file.path.as_ref());
            if !file.hidden {
                out.inspected(ROW, SideSet::HEAD, id);
            }
        }
    }
    for gap in &formats.gaps {
        if files.contains(gap.path.as_ref()) {
            out.unknown(ROW, gap.clone());
        }
    }
    let mut totals = BTreeMap::new();
    let mut examined = 0;
    for statement in &formats.statements {
        if !files.contains(statement.path.as_ref()) {
            continue;
        }
        view.work().draw(statement.text.len() as u64 + 1)?;
        let place = Place::lines(&statement.path, statement.lines);
        let counts = match query_patterns(&statement.text) {
            Ok(known) => known,
            Err(reason) => {
                out.unknown(ROW, place.gap(reason));
                continue;
            }
        };
        examined += 1;
        if counts.uncertain {
            out.unknown(ROW, place.gap(Reason::UnknownForm));
        }
        for (kind, n) in [
            ("wildcard projection", counts.stars),
            ("leading wildcard", counts.leading),
            ("random order", counts.random),
        ] {
            if n > 0 {
                let entry = totals
                    .entry(kind)
                    .or_insert_with(|| (place.clone().named(kind), 0_u64));
                entry.1 += n;
            }
        }
    }
    out.looked(ROW, examined);
    for (kind, (place, count)) in totals {
        let word = if count == 1 {
            "occurrence"
        } else {
            "occurrences"
        };
        out.finding(
            ROW,
            Finding::new(place, format!("{count} {word} of {kind}.")),
        );
    }
    Ok(())
}
