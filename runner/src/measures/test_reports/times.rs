//! The row `test-time`.

use super::{Answers, MeasureId, NAME, View, evidence, gap};
use crate::engine::answer::{Amount, Gap, Place, Reason, Rests, Sides, Value};

/// A test that takes longer than `harness/declared.toml` allows. An entry has the name of a test
/// or `*` as its place, and seconds as its unit.
pub(super) fn run(view: &View<'_>, answers: &mut Answers<'_>) {
    let row = MeasureId("test-time");
    let Some(evidence) = evidence(view, answers, row, NAME) else {
        return;
    };
    let declared = match view.declared() {
        Ok(declared) => declared,
        Err(reason) => return answers.unknown(row, Gap::whole(reason)),
    };
    let limits = declared.limits.iter().filter(|limit| limit.row == row.0);
    let limits: Vec<_> = limits.collect();
    if limits.is_empty() {
        return answers.unknown(row, Gap::whole(Reason::NothingDeclared));
    }
    if limits.iter().any(|limit| limit.unit != "s") {
        return answers.unknown(row, Gap::whole(Reason::UnknownForm));
    }
    for fact in evidence.facts_of(row.0) {
        let Some(name) = fact.name.as_deref() else {
            answers.unknown(row, gap(&fact.item, Reason::UnknownForm));
            continue;
        };
        // The entry for one test counts more than the one for all.
        let own = limits.iter().find(|limit| limit.place == name);
        let limit = own.or_else(|| limits.iter().find(|limit| limit.place == "*"));
        if limit.is_some_and(|limit| fact.value > limit.value) {
            let sides = Sides::head(Value::exact(Amount::Number(fact.value)));
            answers.value(row, Place::project().named(name), sides, Rests::OnPlace);
        } else {
            answers.population(row, [fact.value]);
        }
    }
}
