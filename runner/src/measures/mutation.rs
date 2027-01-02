//! The unit `mutation`. Its rows stand in `measures/mutation.toml`.
//!
//! The check `mutants` has tried small changes of the code, and the adapter says what came of them.

use super::tool_reports::{evidence, findings, shares, whole_number};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Amount, Bound, Place, Reason, Rests, Sides, Value};

/// The unit.
pub(super) const UNIT: Mutation = Mutation;

const NAME: &str = "mutation";

/// The deviation of the normal distribution with 95 % between its two sides.
const DEVIATION: f64 = 1.96;

/// Speaks for the changes that were tried.
#[derive(Clone, Copy, Debug)]
pub(super) struct Mutation;

impl Unit for Mutation {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        for row in ["live-mutants-changed-lines", "emptied-functions"] {
            findings(view, answers, MeasureId(row), NAME);
        }
        for (row, unit) in [
            ("mutation-score", "noticed"),
            ("subsuming-mutation-score", "noticed"),
            ("commit-relevant-mutants", "relevant"),
            ("self-witness-share", "new"),
            ("pie-sensitivity", "part"),
        ] {
            shares(view, answers, MeasureId(row), NAME, unit);
        }
        interval(view, answers, MeasureId("mutation-score"));
        let row = MeasureId("compiler-equal-mutants");
        if let Some(evidence) = evidence(view, answers, row, NAME) {
            for fact in evidence.facts_of(row.0) {
                if let Some(count) = whole_number(fact.value) {
                    // Other code proves nothing, so there can be more of them.
                    let value = Value {
                        amount: Amount::Count(count),
                        bound: Bound::AtLeast,
                    };
                    answers.value(row, named("equal"), Sides::head(value), Rests::OnPlace);
                }
            }
        }
        Ok(())
    }
}

fn named(name: &str) -> Place {
    Place {
        path: None,
        lines: None,
        name: None,
    }
    .named(name)
}

/// Where the share of the whole project lies by a sample, 19 times of 20.
fn interval(view: &View<'_>, answers: &mut Answers<'_>, row: MeasureId) {
    let Ok(evidence) = view.evidence(NAME) else {
        return;
    };
    if !answers.is_due(row) {
        return;
    }
    let of = |unit: &str| {
        let mut facts = evidence.facts_of(row.0);
        facts.find_map(|fact| (fact.unit.as_deref() == Some(unit)).then_some(fact.value))
    };
    let Some((part, all)) = of("noticed").zip(of("all")).filter(|(_, all)| *all > 0.0) else {
        return;
    };
    let (low, high) = wilson(part, all);
    for (name, value) in [("at least", low), ("at most", high)] {
        let value = Value {
            amount: Amount::Number(value),
            bound: Bound::Estimate,
        };
        answers.value(row, named(name), Sides::head(value), Rests::OnPlace);
    }
}

/// The interval of Wilson for `part` of `all`.
pub(super) fn wilson(part: f64, all: f64) -> (f64, f64) {
    let share = part / all;
    let square = DEVIATION * DEVIATION;
    let below = 1.0 + square / all;
    let middle = share + square / (2.0 * all);
    let width = DEVIATION * (share * (1.0 - share) / all + square / (4.0 * all * all)).sqrt();
    (
        ((middle - width) / below).max(0.0),
        ((middle + width) / below).min(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of the table in the paper of Newcombe from 1998, method 3.
    #[test]
    fn the_interval_has_the_printed_values() {
        let round = |(low, high): (f64, f64)| (format!("{low:.4}"), format!("{high:.4}"));
        let text = |low: &str, high: &str| (low.to_owned(), high.to_owned());
        assert_eq!(round(wilson(81.0, 263.0)), text("0.2553", "0.3662"));
        assert_eq!(round(wilson(15.0, 148.0)), text("0.0624", "0.1605"));
        assert_eq!(round(wilson(0.0, 20.0)), text("0.0000", "0.1611"));
        assert_eq!(round(wilson(1.0, 29.0)), text("0.0061", "0.1718"));
    }
}
