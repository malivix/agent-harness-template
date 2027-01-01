//! Report each query pattern once with its frequency and first statement.

use std::collections::{BTreeMap, HashSet};

use super::{Answers, Finding, MeasureId, Reason, SideSet, View, is_sql};
use crate::engine::answer::Place;
use crate::formats::query_patterns;

pub(super) const ROW: MeasureId = MeasureId("sql-smells");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let formats = view.formats()?;
    let mut files = HashSet::new();
    let mut partial = false;
    let mut unknown_pattern = false;
    view.work().draw(
        (view.sources().files.len() + formats.statements.len() + formats.gaps.len()) as u64,
    )?;
    for (id, file) in view.sources().numbered() {
        if file.side.has(SideSet::HEAD) && file.class.may_get_finding() && is_sql(&file.path) {
            files.insert(file.path.as_ref());
            partial |= file.hidden;
            if !file.hidden {
                out.inspected(ROW, SideSet::HEAD, id);
            }
        }
    }
    for gap in &formats.gaps {
        if files.contains(gap.path.as_ref()) {
            partial = true;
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
                partial = true;
                out.unknown(ROW, place.gap(reason));
                continue;
            }
        };
        examined += 1;
        if counts.uncertain {
            unknown_pattern = true;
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
        let scope = if partial || (unknown_pattern && kind == "leading wildcard") {
            " in the statements checked. The count is incomplete."
        } else {
            "."
        };
        let word = if count == 1 {
            "occurrence"
        } else {
            "occurrences"
        };
        out.finding(
            ROW,
            Finding::new(place, format!("{count} {word} of {kind}{scope}")),
        );
    }
    Ok(())
}
