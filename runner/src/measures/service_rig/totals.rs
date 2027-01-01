//! Match the store reads and the settle interval to the effective declaration.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::PairedTotals;
use crate::config::declared::{StoreTotal, TotalSource, service_label};
use crate::engine::answer::{BaseMatch, Finding};
use crate::formats::declared_query;
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("cross-service-rule");

fn source(view: &View<'_>, input: &TotalSource) -> Result<(String, String), Reason> {
    view.work()
        .draw((input.store.len() + input.query.len() + 1) as u64)?;
    if !service_label(&input.store) || !declared_query(&input.query) {
        return Err(Reason::UnknownForm);
    }
    Ok((
        input.store.clone(),
        crate::sha256::hex(input.query.as_bytes()),
    ))
}

fn rules<'a>(view: &View<'a>) -> Result<BTreeMap<String, &'a StoreTotal>, Reason> {
    let mut rules = BTreeMap::new();
    for rule in &view.declared()?.store_totals {
        view.work()
            .draw((rule.name.len() + rule.fault.len() + 1) as u64)?;
        if !service_label(&rule.name)
            || !service_label(&rule.fault)
            || rule.settle_ms == 0
            || rule.left.store == rule.right.store
        {
            return Err(Reason::UnknownForm);
        }
        let name = format!("{} / {}", rule.name, rule.fault);
        if rules.insert(name, rule).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    if rules.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(rules)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    let mut expected = rules(view)?;
    for fact in report.facts_of(ROW.0) {
        let key = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let rule = expected.remove(key).ok_or(Reason::UnclearLink)?;
        let data: PairedTotals = super::decode(view, fact)?;
        let sources = [source(view, &rule.left)?, source(view, &rule.right)?];
        if data.stores != sources
            || data.settle_ms != rule.settle_ms
            || data.previous.len() != tool_reports::expected_bases(view)
        {
            return Err(Reason::UnclearLink);
        }
        let place = tool_reports::place_of(fact);
        let Some(mismatch) = data.mismatch else {
            out.completed_test(ROW, key, BTreeMap::from([("unresolved", 1)]));
            out.unresolved_item(ROW, place.gap(Reason::ReportCut));
            continue;
        };
        let missing = data.previous.iter().filter(|old| old.is_none()).count();
        if missing > 0 {
            out.unresolved_item(ROW, place.gap(Reason::NoBaseReport));
        }
        out.completed_test(
            ROW,
            key,
            BTreeMap::from([
                ("comparisons", 1),
                ("mismatches", usize::from(mismatch)),
                ("unresolved_bases", missing),
            ]),
        );
        if mismatch {
            let mut finding = Finding::new(
                place,
                format!(
                    "The two totals disagree after the fixture settled for {} ms. They agreed without the failure.",
                    rule.settle_ms
                ),
            );
            finding.at_base = data
                .previous
                .into_iter()
                .map(|old| {
                    old.map_or_else(
                        || BaseMatch::NotKnown(finding.place.gap(Reason::NoBaseReport)),
                        BaseMatch::from,
                    )
                })
                .collect();
            out.finding(ROW, finding);
        }
    }
    if !expected.is_empty() {
        return Err(Reason::NotReported);
    }
    Ok(())
}
