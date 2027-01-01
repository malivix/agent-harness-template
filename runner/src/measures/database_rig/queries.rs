//! Compare each stable query against its own observations at the merge bases.
use super::{Answers, BTreeMap, BaseMatch, Finding, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::Preparation;
use crate::engine::answer::Gap;
use crate::measures::schema;

pub(super) const ROW: MeasureId = MeasureId("queries-off-schema");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let report = tool_reports::for_grouping(view, out, ROW, NAME.0)?;
    let Some(report) = report.filter(|data| {
        data.done.get(ROW.0).is_some_and(|done| done.len() == 1)
            && data.left_out_of(ROW.0).next().is_none()
    }) else {
        out.unknown(ROW, Gap::whole(Reason::QueryNotChecked));
        return schema::query_names(view, out, ROW);
    };
    let expected = super::expected_bases(view);
    let mut total = 0;
    let mut readable = 0;
    let mut issues = 0;
    for fact in report.facts_of(ROW.0) {
        let place = tool_reports::place_of(fact);
        let text = super::payload(view, fact)?;
        let (head, prior): (Preparation, Vec<Option<Preparation>>) =
            serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
        if prior.len() != expected {
            return Err(Reason::NoBaseReport);
        }
        total += 1;
        if head == Preparation::Unknown {
            out.unknown(ROW, place.gap(Reason::QueryNotChecked));
            continue;
        }
        readable += 1;
        let message = match head {
            Preparation::Invalid => "the database could not resolve a name in this query",
            Preparation::WrongType => "the result columns do not match the declared types",
            Preparation::WrongArity => "the insert supplies the wrong number of values",
            Preparation::Fits | Preparation::Unknown => continue,
        };
        issues += 1;
        let mut finding = Finding::new(place, message);
        finding.at_base = prior
            .into_iter()
            .map(|old| match old {
                Some(Preparation::Unknown) => {
                    BaseMatch::NotKnown(finding.place.gap(Reason::QueryNotChecked))
                }
                _ => BaseMatch::from(old == Some(head)),
            })
            .collect();
        out.finding(ROW, finding);
    }
    out.completed_test(
        ROW,
        "queries",
        BTreeMap::from([("readable", readable), ("total", total), ("broken", issues)]),
    );
    Ok(())
}
