//! Whether a change made a finding, and the words for one.

use crate::engine::answer::{
    BaseValue, Claim, Comparison, Direction, Finding, Newness, Outcome, Place, Reason,
};
use crate::measures::{Crossing, Judged, LimitKind, Row, Scope};
use crate::walk::path_text;

/// How a finding stands to the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Standing {
    /// It is beyond its limit, and the change brought it there.
    Worse,
    /// It can be, and nobody can say. It is never shown as worse and never as fine.
    Open,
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
        (finding, newness, standing)
    })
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
            if row.text.scope == Scope::Project {
                Standing::Open
            } else {
                Standing::Worse
            }
        }
        Newness::NotAsked => match finding.sides.compare(bad_side(row)) {
            Comparison::Worse | Comparison::NoBase => Standing::Worse,
            Comparison::NotWorse => Standing::Fine,
            Comparison::NotComparable => Standing::Open,
        },
    }
}

fn bad_side(row: &Row) -> Direction {
    let limit = &row.text.limit;
    let is_below = limit.under.is_some() || limit.up_to.is_some();
    let of_edge = if is_below {
        Direction::Below
    } else {
        Direction::Above
    };
    limit.bad.unwrap_or(of_edge)
}

/// The row waits for something that the project does not have. That is no doubt about the change.
pub(super) fn is_not_set_up(outcome: &Outcome) -> bool {
    let is_missing = |why: &Reason| {
        matches!(
            why,
            Reason::NothingDeclared
                | Reason::NoTaskText
                | Reason::ToolAbsent
                | Reason::TooFewValues
                | Reason::NotBuilt
                | Reason::LimitNotProven
        )
    };
    matches!(outcome, Outcome::Unknown { why, .. } if why.iter().all(is_missing))
}

/// What was found: the text of a finding, or the value with the one before.
pub(super) fn what(row: &Row, finding: &Finding) -> String {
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
