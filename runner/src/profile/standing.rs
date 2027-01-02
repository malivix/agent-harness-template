//! Whether a change made a finding, and the words for one.

use crate::engine::answer::{
    BaseValue, Claim, Comparison, Direction, Finding, Newness, Outcome, Place,
};
use crate::measures::{Crossing, Judged, Level, LimitKind, Row, Scope};
use crate::walk::path_text;

/// How a finding stands to the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Standing {
    /// It is beyond its limit, and the change brought it there.
    Worse,
    /// It can be, and nobody can say. It is never shown as worse and never as fine.
    Open,
    /// It is or can be worse and is only a number: one of the whole project, or one of a row on which
    /// nobody acts. It stands in the table of the profile and is never called worse.
    Counted,
    /// It was there before, or it is within its limit.
    Fine,
}

/// The findings of an outcome with their standing.
pub(super) fn findings<'a>(
    row: &'a Row,
    judged: &'a Judged,
) -> impl Iterator<Item = (&'a Finding, &'a Newness, Standing)> {
    let found: &[(Finding, Newness)] = match &judged.outcome {
        Outcome::Found { rows, .. } => rows,
        Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => &[],
    };
    let crossings = judged.crossings.iter().copied().map(Some);
    let crossings = crossings.chain(std::iter::repeat(None));
    let both = found.iter().zip(crossings);
    both.map(move |((finding, newness), crossing)| {
        // Without a crossing nobody compared it with its limit.
        let standing = crossing.map_or(Standing::Open, |crossing| {
            standing(row, finding, newness, crossing)
        });
        let is_told = matches!(standing, Standing::Worse | Standing::Open);
        let standing = if is_told && is_counted(row, judged, finding) {
            Standing::Counted
        } else {
            standing
        };
        (finding, newness, standing)
    })
}

fn is_counted(row: &Row, judged: &Judged, finding: &Finding) -> bool {
    // A package size is compared only to an explicit project budget.
    // It is an individual artifact even though it has no source file.
    let budget = row.unit.0 == "builds" && row.text.limit.kind == LimitKind::Declared;
    if budget || row.text.has_own_limit || judged.level >= Level::Medium {
        return false;
    }
    let of_project = row.text.claim == Claim::Value && finding.place.path.is_none();
    let value = || finding.sides.head.amount.as_number();
    let of_row = || row.text.counted.is_some_and(|counted| counted.has(value()));
    of_project || of_row()
}

fn standing(row: &Row, finding: &Finding, newness: &Newness, crossing: Crossing) -> Standing {
    match crossing {
        Crossing::Beyond | Crossing::ByUnit => {}
        // Such a row shows each finding.
        Crossing::NoMark if row.text.limit.kind == LimitKind::Each => {}
        Crossing::NotComparable => return Standing::Open,
        Crossing::NoMark | Crossing::Within | Crossing::TooFew => return Standing::Fine,
    }
    match newness {
        Newness::New => Standing::Worse,
        Newness::Old => Standing::Fine,
        Newness::NotKnown(_) => Standing::Open,
        // A row about the change or the run finds only what they brought. In the whole project
        // it can be old.
        Newness::NotAsked if finding.sides.bases.is_empty() => {
            if matches!(row.text.scope, Scope::Project | Scope::Declared) {
                Standing::Open
            } else {
                Standing::Worse
            }
        }
        Newness::NotAsked => match finding.sides.compare(bad_side(row, &finding.place)) {
            Comparison::Worse | Comparison::NoBase => Standing::Worse,
            Comparison::NotWorse => Standing::Fine,
            Comparison::NotComparable => Standing::Open,
        },
    }
}

fn bad_side(row: &Row, place: &Place) -> Direction {
    let limit = &row.text.limit;
    if row.id.0 == "laplace-trend" && !row.text.has_own_limit {
        return Direction::Above;
    }
    // These rows include both a minimum and a maximum. The last component
    // is unambiguous because a recorder label cannot contain spaces or slashes.
    let metric = place
        .name
        .as_deref()
        .and_then(|s| s.rsplit_once(" / "))
        .map(|(_, m)| m);
    if (row.id.0 == "k-anonymity"
        && limit.kind == LimitKind::Declared
        && matches!(metric, Some("k" | "l")))
        || (row.id.0 == "worst-slice-gap"
            && !row.text.has_own_limit
            && metric != Some("largest gap"))
    {
        return Direction::Below;
    }
    let is_below = limit.under.is_some()
        || limit.up_to.is_some()
        || (limit.kind == LimitKind::Declared
            && matches!(
                row.id.0,
                "availability-bound"
                    | "iso-25012-data-quality"
                    | "availability-mttr"
                    | "bounded-staleness"
            ));
    let of_edge = if is_below {
        Direction::Below
    } else {
        Direction::Above
    };
    limit.bad.unwrap_or(of_edge)
}

/// The limit in words. Empty for a row that shows each finding or marks none.
pub(super) fn limit(row: &Row) -> &str {
    if matches!(row.text.limit.kind, LimitKind::Each | LimitKind::Trend) {
        return "";
    }
    row.text.threshold.trim_end_matches('.')
}

/// The row waits for something that the project does not have. That is no doubt about the change.
pub(super) fn is_not_set_up(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Unknown { why, .. } if why.iter().all(|own| own.is_not_set_up()))
}

/// A project-wide change has one difference per distinct base value.
fn reach_change(finding: &Finding) -> Option<String> {
    use crate::engine::answer::{Amount, Bound};
    let head = finding.sides.head;
    if head.bound != Bound::Exact || finding.sides.bases.is_empty() {
        return None;
    }
    let mut changes = Vec::new();
    for base in &finding.sides.bases {
        let BaseValue::Known { value, .. } = base else {
            return None;
        };
        if value.bound != Bound::Exact {
            return None;
        }
        let delta = head.amount.as_number()? - value.amount.as_number()?;
        let sign = if delta > 0.0 { "+" } else { "" };
        let text = format!("{sign}{}", Amount::Number(delta));
        if !changes.contains(&text) {
            changes.push(text);
        }
    }
    let unit = match changes.as_slice() {
        [one] if one == "+1" || one == "-1" => "module",
        _ => "modules",
    };
    Some(format!("{} {unit}", changes.join(" or ")))
}

/// What was found: the text of a finding, or the value with the one before.
pub(super) fn what(row: &Row, finding: &Finding) -> String {
    if row.id.0 == "reach-acd" {
        return reach_change(finding).unwrap_or_else(|| "change in modules unknown".to_owned());
    }
    if row.id.0 == "cache-false-reuse" && finding.place.name.as_deref() == Some("false reuse") {
        return format!("{} · {}", finding.sides.head, finding.text);
    }
    if let Some(review) = &finding.question {
        let line = format!("{} · {}", finding.text, review.status);
        if review.remaining > 0 {
            return format!("{line} · {} more outside this review", review.remaining);
        }
        return line;
    }
    if row.text.claim != Claim::Value {
        return finding.text.clone();
    }
    let head = finding.sides.head;
    match before(finding) {
        before if before.is_empty() => head.to_string(),
        before => format!("{head}, before {before}"),
    }
}

/// The values at the merge bases, each once. Empty when the row does not look at them.
pub(super) fn before(finding: &Finding) -> String {
    let mut all: Vec<String> = Vec::new();
    for base in &finding.sides.bases {
        let text = match base {
            BaseValue::Known { value, .. } => value.to_string(),
            BaseValue::Absent => "none".to_owned(),
            BaseValue::Unknown(reason) => format!("not known ({reason})"),
        };
        if !all.contains(&text) {
            all.push(text);
        }
    }
    all.join(" or ")
}

/// `src/a.rs:4 total`. Empty for the whole project.
pub(super) fn at(place: &Place) -> String {
    let path = place.path.as_deref().map_or_default(path_text);
    let line = place.lines.map_or_default(|at| format!(":{}", at.first));
    let name = place.name.as_deref().unwrap_or_default();
    format!("{path}{line} {name}").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::{BaseValue, Crossing, Finding, Newness, Place, Standing, standing};
    use crate::engine::answer::{Amount, Sides, Value};
    use crate::measures::Catalog;

    #[test]
    fn a_cohesion_limit_cannot_show_a_regression_without_a_comparison() {
        let catalog = Catalog::load().unwrap();
        let hit = Finding::new(Place::project(), "");
        for id in ["lcom-henderson-sellers", "tcc-lcc", "relational-cohesion"] {
            let row = catalog.find(id).unwrap();
            assert_eq!(
                standing(row, &hit, &Newness::NotAsked, Crossing::Beyond),
                Standing::Open,
                "{id}"
            );
        }
    }

    #[test]
    fn average_reach_shows_the_change_in_modules_for_each_base() {
        let catalog = Catalog::load().unwrap();
        let row = catalog.find("reach-acd").unwrap();
        let value = |n| Value::exact(Amount::Number(n));
        let mut hit = Finding::new(Place::project(), "");
        hit.sides = Sides::head(value(2.5));
        for n in [2.25, 2.25, 3.0] {
            hit.sides.bases.push(BaseValue::same(value(n)));
        }
        assert_eq!(super::what(row, &hit), "+0.25 or -0.5 modules");
        hit.sides.bases.push(BaseValue::Absent);
        assert_eq!(super::what(row, &hit), "change in modules unknown");
    }

    #[test]
    fn lower_availability_is_worse_when_the_goal_is_missed() {
        let catalog = Catalog::load().unwrap();
        let row = catalog.find("availability-bound").unwrap();
        let mut hit = Finding::new(Place::project(), "");
        for (prior, expected) in [(0.99, Standing::Worse), (0.80, Standing::Fine)] {
            hit.sides = Sides::head(Value::exact(Amount::Number(0.90)));
            hit.sides
                .bases
                .push(BaseValue::same(Value::exact(Amount::Number(prior))));
            assert_eq!(
                standing(row, &hit, &Newness::NotAsked, Crossing::Beyond),
                expected
            );
        }
    }
}
