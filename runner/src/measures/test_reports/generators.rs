//! The row `generator-label-coverage`.

use super::{Answers, MeasureId, NAME, View, evidence, gap, whole_number};
use crate::engine::answer::{Amount, Gap, Place, Reason, Rests, Sides, Value};

/// How many standard deviations the interval is wide on each side. By chance the truth is outside
/// of it once in a billion runs, so it may be asked again after each batch of inputs. `QuickCheck`
/// uses the same certainty.
const WIDTH: f64 = 6.109;

/// A share that is only this part of the wanted one is still good enough.
const TOLERANCE: f64 = 0.9;

/// Labels that are seen less often than wanted. An entry in `harness/declared.toml` has
/// `property#label` as its place and the wanted share as its value, with the unit `%`.
///
/// | The interval of the seen share | The label |
/// | --- | --- |
/// | ends below the wanted share | is a finding |
/// | starts above the wanted share with its tolerance | is good |
/// | neither | needs more inputs: unknown |
pub(super) fn labels(view: &View<'_>, answers: &mut Answers<'_>) {
    let row = MeasureId("generator-label-coverage");
    let Some(evidence) = evidence(view, answers, row, NAME) else {
        return;
    };
    let declared = match view.declared() {
        Ok(declared) => declared,
        Err(reason) => return answers.unknown(row, Gap::whole(reason)),
    };
    let count = |name: &str, unit: &str| {
        let mut facts = evidence.facts_of(row.0);
        let is_it = |text: Option<&str>, own: Option<&str>| text == Some(name) && own == Some(unit);
        facts.find(|fact| is_it(fact.name.as_deref(), fact.unit.as_deref()))
    };
    let mut is_declared = false;
    for limit in declared.limits.iter().filter(|limit| limit.row == row.0) {
        is_declared = true;
        let wanted = limit.value / 100.0;
        let property = limit.place.split_once('#').map(|(property, _)| property);
        let (Some(property), true) = (property, limit.unit == "%" && (0.0..=1.0).contains(&wanted))
        else {
            answers.unknown(row, gap(&limit.place, Reason::UnknownForm));
            continue;
        };
        let used = count(property, "used").and_then(|fact| whole_number(fact.value));
        // A label that never came is not in the report.
        let seen = count(&limit.place, "label").map_or(Some(0), |fact| whole_number(fact.value));
        let (Some(whole @ 1..), Some(part)) = (used, seen) else {
            answers.unknown(row, gap(&limit.place, Reason::NotReported));
            continue;
        };
        let share = Amount::Share { part, whole };
        let Some([low, high]) = interval(share, whole) else {
            answers.unknown(row, gap(&limit.place, Reason::Undefined));
            continue;
        };
        if high < wanted {
            let sides = Sides::head(Value::exact(share));
            let place = Place::project().named(&limit.place);
            answers.value(row, place, sides, Rests::OnPlace);
        } else if low >= TOLERANCE * wanted {
            answers.population(row, share.as_number());
        } else {
            answers.unknown(row, gap(&limit.place, Reason::TooFewValues));
        }
    }
    if !is_declared {
        answers.unknown(row, Gap::whole(Reason::NothingDeclared));
    }
}

/// The interval of Wilson (1927) for a share of `whole` inputs.
fn interval(share: Amount, whole: u64) -> Option<[f64; 2]> {
    let count = Amount::Count(whole).as_number()?;
    let share = share.as_number()?;
    let square = WIDTH * WIDTH / count;
    let middle = share + square / 2.0;
    let half = WIDTH * (share * (1.0 - share) / count + square / (4.0 * count)).sqrt();
    Some([middle - half, middle + half].map(|edge| edge / (1.0 + square)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interval_solves_its_equation() {
        for (part, whole) in [(0, 40), (3, 40), (500, 1000), (40, 40)] {
            let share = Amount::Share { part, whole };
            let seen = share.as_number().unwrap();
            let count = Amount::Count(whole).as_number().unwrap();
            for edge in interval(share, whole).unwrap() {
                // At an edge the seen share is exactly so many deviations away.
                let away = (seen - edge).powi(2) * count;
                let wanted = WIDTH * WIDTH * edge * (1.0 - edge);
                assert!((away - wanted).abs() < 1e-9, "{part} {whole} {edge}");
            }
        }
    }
}
