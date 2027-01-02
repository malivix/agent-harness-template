//! The unit `tool_reports`. Its rows stand in `measures/tool_reports.toml`.

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;

mod joined;

pub(super) use joined::{evidence, findings, for_grouping, gap, place_of, shares, whole_number};

/// Preserve ordered base readings for a complete numeric observation.
pub(super) fn series(current: f64, old: Vec<f64>) -> crate::engine::answer::Sides {
    use crate::engine::answer::{Amount, BaseValue, Value};
    let exact = |x| Value::exact(Amount::Number(x));
    crate::engine::answer::Sides {
        head: exact(current),
        bases: old.into_iter().map(|x| BaseValue::same(exact(x))).collect(),
    }
}

/// Visit individual observations after accounting for missing reports and read cost.
pub(super) fn observations<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    row: MeasureId,
    adapter: &str,
) -> Result<impl Iterator<Item = &'a crate::adapters::EvidenceFact> + use<'a>, Reason> {
    Ok(for_grouping(view, out, row, adapter)?
        .into_iter()
        .flat_map(move |report| report.facts_of(row.0)))
}

/// A report with per-item counts needs a stable name for each place.
pub(super) fn named_place(
    fact: &crate::adapters::EvidenceFact,
) -> Result<(&str, crate::engine::answer::Place), Reason> {
    let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
    Ok((name, place_of(fact)))
}

/// The unit.
pub(super) const UNIT: ToolReports = ToolReports;

const NAME: &str = "tool_reports";

/// Speaks for the reports of compilers, linters and formatters.
#[derive(Debug)]
pub(super) struct ToolReports;

impl Unit for ToolReports {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [
            "type-and-lint-findings",
            "formatter-differences",
            "lock-across-wait",
            "useless-operations",
            "match-exhaustiveness",
        ] {
            findings(view, answers, MeasureId(row), NAME);
        }
        shares(view, answers, MeasureId("type-coverage"), NAME, "known");
        Ok(())
    }
}

pub(super) fn expected_bases(view: &View<'_>) -> usize {
    view.sources()
        .change
        .bases
        .as_ref()
        .map_or(1, |b| b.len().max(1))
}

/// Charge structured observations before decoding any of their fields.
pub(super) fn payload<'a>(
    view: &View<'_>,
    fact: &'a crate::adapters::EvidenceFact,
) -> Result<&'a str, Reason> {
    let text = fact.text.as_deref().ok_or(Reason::ReportCut)?;
    view.work().draw(text.len() as u64)?;
    Ok(text)
}

/// Only facts about items an adapter finished can corroborate a source finding.
pub(super) fn completed<'a>(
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
