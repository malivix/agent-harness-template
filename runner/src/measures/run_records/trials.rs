//! What a zero after many trials still allows.

use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::measures::{Answers, MeasureId, PastRuns, View};

pub(super) const ROW: MeasureId = MeasureId("failure-free-bound");

/// With 95 % certainty the true share of failures, in percent, is below this value. It holds only for
/// trials that are drawn at random and do not depend on each other: a fixed test that runs a hundred
/// times is one trial.
fn bound(trials: u32) -> f64 {
    let share = 1.0 - 0.05_f64.powf(1.0 / f64::from(trials));
    (share * 10_000.0).round() / 100.0
}

/// Next to each zero of a test with random values what it can rule out.
pub(super) fn answer(_: &View<'_>, past: &PastRuns, out: &mut Answers<'_>) -> Result<(), Reason> {
    let facts = past.evidence.iter().flat_map(|own| &own.facts);
    let tried = facts.filter_map(|fact| Some((fact, fact.tries.filter(|tries| *tries > 0)?)));
    let mut has_trials = false;
    for (fact, tries) in tried {
        has_trials = true;
        out.looked(ROW, 1);
        if fact.value == 0.0 {
            let place = Place::project().named(fact.name.as_deref().unwrap_or(&fact.item));
            let value = Sides::head(Value::exact(Amount::Number(bound(tries))));
            out.value(ROW, place, value, Rests::OnPlace);
        }
    }
    has_trials.then_some(()).ok_or(Reason::NoTrials)
}
