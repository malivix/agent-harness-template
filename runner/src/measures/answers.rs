//! The `Answers` type.

use super::{MeasureId, Row, RowReport};
use crate::engine::Work;
use crate::engine::answer::{
    Amount, Claim, Finding, Gap, Measurement, Place, Reason, Rests, RowAnswers, Sides, Value,
};
use crate::engine::facts::{FactGroup, FactSet, SourceLanguage};

/// Takes what a unit says about its due rows. What it says about another row is dropped.
#[derive(Debug)]
pub struct Answers<'a> {
    rows: Vec<(&'a Row, RowReport)>,
}

impl<'a> Answers<'a> {
    /// For these due rows of one unit.
    #[must_use]
    pub fn new(rows: &[&'a Row]) -> Self {
        let rows = rows.iter().map(|&row| {
            let report = RowReport::silent(row.id);
            (row, report)
        });
        Self {
            rows: rows.collect(),
        }
    }

    /// One analysis may serve several rows. Keep its failure on the requested rows alone.
    pub(super) fn answer_due(
        &mut self,
        rows: &[MeasureId],
        run: impl FnOnce(&mut Self) -> Result<(), Reason>,
    ) {
        if rows.iter().any(|&row| self.is_due(row))
            && let Err(why) = run(self)
        {
            for &row in rows {
                if self.is_due(row) {
                    self.unknown(row, Gap::whole(why));
                }
            }
        }
    }

    /// True when the row is due. A unit asks before it does work for one row only.
    #[must_use]
    pub fn is_due(&self, row: MeasureId) -> bool {
        self.rows.iter().any(|(due, _)| due.id == row)
    }

    /// True when the row looks at code in `language`.
    pub(super) fn reads(&self, row: MeasureId, language: SourceLanguage) -> bool {
        let mut rows = self.rows.iter();
        rows.any(|(due, _)| due.id == row && due.reads(language))
    }

    /// Record a successful read of an input without a language record.
    pub(super) fn inspected(
        &mut self,
        row: MeasureId,
        side: crate::engine::facts::SideSet,
        file: crate::engine::facts::FileId,
    ) {
        if let Some((_, report)) = self.find(row) {
            report.inputs.push((side, file));
        }
    }

    /// Says that `examined` more items were looked at. Every row needs it, also with 0.
    pub fn looked(&mut self, row: MeasureId, examined: u64) {
        if let Some((_, report)) = self.find(row) {
            let sum = report
                .answers
                .examined
                .unwrap_or(0)
                .saturating_add(examined);
            report.answers.examined = Some(sum);
        }
    }

    /// Adds a finding to a presence or an absence row.
    pub fn finding(&mut self, row: MeasureId, finding: Finding) {
        self.add(row, |claim, answers| {
            let fits = claim != Claim::Value;
            if fits {
                answers.findings.push(finding);
            }
            fits
        });
    }

    /// Adds a value to a value row. Give the values of the places that the change touches; the
    /// others belong into [`Answers::population`], which takes far less memory.
    pub fn value(&mut self, row: MeasureId, place: Place, sides: Sides, rests: Rests) {
        self.add(row, |claim, answers| {
            let fits = claim == Claim::Value;
            if fits {
                answers.values.push(Measurement {
                    place,
                    sides,
                    rests,
                });
            }
            fits
        });
    }

    /// A named project estimate from the current reading, with its interpretation.
    pub(super) fn estimate(
        &mut self,
        row: MeasureId,
        (name, value): (&str, f64),
        rests: Rests,
        text: String,
    ) {
        let place = Place::project().named(name);
        self.explain(row, &place, text);
        self.value(
            row,
            place,
            Sides::head(Value::exact(Amount::Number(value))),
            rests,
        );
    }

    /// A helper kept alive by tests, separate from the unused names.
    pub(super) fn test_only(&mut self, row: MeasureId, place: Place) {
        if let Some((_, report)) = self.find(row) {
            report.test_only.push(place);
        }
    }

    /// Keep a declared break visible without counting it as undeclared.
    pub(super) fn declared_break(&mut self, row: MeasureId, place: Place) {
        if let Some((_, report)) = self.find(row) {
            report.declared_breaks.push(place);
        }
    }

    /// A fallback can answer the new case. Keep its location outside the findings.
    pub(super) fn covered_by_default(&mut self, row: MeasureId, place: Place) {
        if let Some((_, report)) = self.find(row) {
            report.covered_by_default.push(place);
        }
    }

    /// A set can lose a member even if the total does not change.
    pub(super) fn newly_missing(&mut self, row: MeasureId, place: &Place, count: u64) {
        if let Some((_, report)) = self.find(row) {
            report.newly_missing.insert(place.clone(), count);
        }
    }

    /// Keep a companion value or an answered question visible without a mark.
    pub(super) fn informational(&mut self, row: MeasureId, place: &Place) {
        if let Some((_, report)) = self.find(row) {
            report.informational.insert(place.clone());
        }
    }

    /// Keep a measurement without applying a category that does not fit it.
    /// A limit set by the project still applies.
    pub(super) fn informational_by_default(&mut self, row: MeasureId, place: &Place) {
        if let Some((due, report)) = self.find(row)
            && (!due.text.has_own_limit || due.text.limit.kind == super::LimitKind::Declared)
        {
            report.informational.insert(place.clone());
        }
    }

    /// An existing criterion with different lower limits by item category.
    pub(super) fn minimum(&mut self, row: MeasureId, place: &Place, minimum: f64) {
        if let Some((due, report)) = self.find(row)
            && (!due.text.has_own_limit
                || due.text.limit.kind == super::LimitKind::Declared
                || (row.0 == "goodput-under-overload"
                    && due.text.limit.kind == super::LimitKind::Worse))
        {
            report.minimums.insert(place.clone(), minimum);
        }
    }

    /// Keep a declared comparison in its native units, even if its display is rounded.
    pub(super) fn declared_result(
        &mut self,
        row: MeasureId,
        place: &Place,
        result: super::Crossing,
    ) {
        if let Some((due, report)) = self.find(row)
            && due.text.limit.kind == super::LimitKind::Declared
        {
            report.declared_results.insert(place.clone(), result);
        }
    }

    /// Keep a boundary derived from the observation unless the project supplied its own limit.
    pub(super) fn derived_result(
        &mut self,
        row: MeasureId,
        place: &Place,
        result: super::Crossing,
    ) {
        if let Some((due, report)) = self.find(row)
            && !due.text.has_own_limit
            && due.text.limit.kind == super::LimitKind::Fixed
        {
            report.declared_results.insert(place.clone(), result);
        }
    }

    /// A raw factor threshold cannot be applied to a logarithm.
    pub(super) fn log_factor(&mut self, row: MeasureId, place: &Place, crossed: super::Crossing) {
        if let Some((due, report)) = self.find(row) {
            let result = if due.text.has_own_limit {
                super::Crossing::NotComparable
            } else {
                crossed
            };
            report.declared_results.insert(place.clone(), result);
        }
    }

    /// A partial observation can supply a number but cannot settle the comparison.
    pub(super) fn incomplete_comparison(&mut self, row: MeasureId, place: &Place) {
        if let Some((_, report)) = self.find(row) {
            report
                .declared_results
                .insert(place.clone(), super::Crossing::NotComparable);
        }
    }

    /// A comparison still needs separated intervals after a project sets an edge.
    pub(super) fn overlapping_rates(&mut self, row: MeasureId, place: &Place, sides: &Sides) {
        if let Some((due, report)) = self.find(row)
            && matches!(
                due.text.limit.kind,
                super::LimitKind::Worse | super::LimitKind::New
            )
            && due.text.limit.crossing(sides, &[]) == super::Crossing::Beyond
        {
            report
                .declared_results
                .insert(place.clone(), super::Crossing::NotComparable);
        }
    }

    /// An owner can replace the numeric limit without separating a paired test.
    pub(super) fn paired_result(
        &mut self,
        row: MeasureId,
        place: &Place,
        rates: [f64; 2],
        default: super::Crossing,
    ) -> Option<String> {
        use super::Crossing;
        let (due, report) = self.find(row)?;
        let limit = &due.text.limit;
        let edges = rates.map(|n| limit.edge(Value::exact(Amount::Number(n))));
        let custom = due.text.has_own_limit && !edges.contains(&Crossing::ByUnit);
        let result = if !custom {
            default
        } else if edges.contains(&Crossing::Within) {
            Crossing::Within
        } else if edges == [Crossing::Beyond; 2] {
            Crossing::Beyond
        } else {
            Crossing::NotComparable
        };
        report.declared_results.insert(place.clone(), result);
        custom.then(|| limit.to_string())
    }

    /// Project limits on the gap do not apply to the individual success rates.
    pub(super) fn group_result(&mut self, row: MeasureId, place: &Place, result: super::Crossing) {
        if let Some((due, report)) = self.find(row) {
            if due.text.has_own_limit {
                report.informational.insert(place.clone());
            } else {
                report.declared_results.insert(place.clone(), result);
            }
        }
    }

    /// One undecidable item cannot invalidate a different item on the same line.
    pub(super) fn unresolved_item(&mut self, row: MeasureId, gap: Gap) {
        if let Some((_, report)) = self.find(row) {
            report.item_gaps.push(gap);
        }
    }

    /// Record counts only after validating the complete comparison.
    pub(super) fn completed_test(
        &mut self,
        row: MeasureId,
        name: &str,
        counts: std::collections::BTreeMap<&'static str, usize>,
    ) {
        if let Some((_, report)) = self.find(row) {
            report.test_runs.insert(name.to_owned(), counts);
        }
    }

    pub(super) fn library_choices(&mut self, row: MeasureId, choices: Vec<super::LibraryChoice>) {
        if let Some((_, report)) = self.find(row) {
            report.library_choices = choices;
        }
    }

    /// Record the share even when every key was read at startup.
    pub(super) fn startup(&mut self, row: MeasureId, part: u64, whole: u64) {
        if let Some((_, report)) = self.find(row) {
            report.startup = Some((part, whole));
        }
    }

    /// Display a comparison shared by the row without adding it to the sample.
    pub(super) fn explain_all(&mut self, row: MeasureId, text: &str) {
        if let Some((_, report)) = self.find(row) {
            for value in &report.answers.values {
                report.notes.insert(value.place.clone(), text.to_owned());
            }
        }
    }

    /// Adds context for a measured value without changing its identity or rank.
    pub(super) fn explain(&mut self, row: MeasureId, place: &Place, text: String) {
        if let Some((_, report)) = self.find(row) {
            report.notes.insert(place.clone(), text);
        }
    }

    /// Adds the values of places that the change does not touch. Together with those of
    /// [`Answers::value`] they are the population of a percentile. When the change touches no
    /// place at all, they show that the unit measured and had nothing to report.
    pub fn population(&mut self, row: MeasureId, values: impl IntoIterator<Item = f64>) {
        if let Some((_, report)) = self.find(row) {
            report.population.extend(values);
            report.answers.others = report.population.len() as u64;
        }
    }

    /// Keep a full population for each named quantity, never mixing their scales.
    pub(super) fn distribution(
        &mut self,
        row: MeasureId,
        name: &'static str,
        mut values: Vec<f64>,
    ) {
        if let Some((_, report)) = self.find(row) {
            values.sort_unstable_by(f64::total_cmp);
            report.by_name.insert(name, values);
        }
    }

    /// A fixed sample already includes each of the changed functions chosen for it.
    /// Adding all changed functions would bias the rank towards the current edit.
    pub(super) fn sample(&mut self, row: MeasureId, values: Vec<f64>, others: u64) {
        if let Some((_, report)) = self.find(row) {
            report.sampled = true;
            report.population = values;
            report.answers.others = others;
        }
    }

    /// All places, including the changed ones. A lower bound with no known
    /// upper bound contributes positive infinity to this comparison only.
    pub(super) fn upper_population(&mut self, row: MeasureId, mut values: Vec<f64>) {
        if let Some((_, report)) = self.find(row) {
            values.sort_unstable_by(f64::total_cmp);
            report.upper_population = values;
        }
    }

    /// Says what could not be judged. The row is then never clear.
    pub fn unknown(&mut self, row: MeasureId, gap: Gap) {
        if let Some((_, report)) = self.find(row) {
            report.answers.gaps.push(gap);
        }
    }

    /// Says what could not be judged and hides nothing new, because it was in doubt before the change
    /// too. The row is then never clear either.
    pub(super) fn unknown_before(&mut self, row: MeasureId, gap: Gap) {
        if let Some((_, report)) = self.find(row) {
            report.answers.old_gaps.push(gap);
        }
    }

    /// Says that the unit looked at each gap and each unclear link of the row, on every side. It named
    /// those that can hide something new with [`Answers::unknown`], and [`Finding::at_base`] counts
    /// those that can hide the finding at a base. All others are then no doubt about the change, and
    /// `Answers::unknown_before` names them.
    pub fn weighed(&mut self, row: MeasureId) {
        if let Some((_, report)) = self.find(row) {
            report.answers.is_weighed = true;
        }
    }

    /// The reports, in the order of the rows. `result` is what the unit returned, and `work` is
    /// the one of its view. An error that the unit met and did not pass on counts as well.
    ///
    /// What the unit found stays found. It is not called new any more, because what the unit says
    /// about the base after an error may be a guess.
    #[must_use]
    pub fn finish(self, result: Result<(), Reason>, work: &Work) -> Vec<RowReport> {
        let stopped = [result.err(), work.stopped()];
        let missed = work.missed();
        let reports = self.rows.into_iter().map(|(row, mut report)| {
            for reason in stopped.into_iter().flatten() {
                add_fault(&mut report.answers, reason);
            }
            for &(groups, reason) in &missed {
                if groups == BASE && row.facts.has(FactGroup::Base) {
                    report.answers.base_fault.get_or_insert(reason);
                } else if row.facts.meets(groups) {
                    add_fault(&mut report.answers, reason);
                }
            }
            if !report.sampled && report.by_name.is_empty() {
                let own = report.answers.values.iter();
                let own = own.filter_map(|value| value.sides.head.amount.as_number());
                report.population.extend(own);
            }
            report.population.sort_unstable_by(f64::total_cmp);
            report
        });
        reports.collect()
    }

    fn find(&mut self, row: MeasureId) -> Option<&mut (&'a Row, RowReport)> {
        // A unit has at most 18 rows.
        self.rows.iter_mut().find(|(due, _)| due.id == row)
    }

    /// A value for a presence row, or a finding for a value row, is a mistake of the unit. It
    /// must not be lost, so it becomes a gap.
    fn add(&mut self, row: MeasureId, put: impl FnOnce(Claim, &mut RowAnswers) -> bool) {
        if let Some((due, report)) = self.find(row)
            && !put(due.text.claim, &mut report.answers)
        {
            report.answers.gaps.push(Gap::whole(Reason::NotReported));
        }
    }
}

/// A missing base alone leaves the head as it is.
const BASE: FactSet = FactSet::of(&[FactGroup::Base]);

/// Makes a row incomplete on every side.
fn add_fault(answers: &mut RowAnswers, reason: Reason) {
    let gap = Gap::whole(reason);
    if !answers.gaps.contains(&gap) {
        answers.gaps.push(gap);
    }
    answers.base_fault.get_or_insert(reason);
}

#[cfg(test)]
mod tests;
