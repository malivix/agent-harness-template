//! Whether two cases stand close to the same limit.

use std::collections::BTreeMap;

use crate::engine::answer::{Amount, Outcome};
use crate::measures::Judged;
use crate::parsers::facts::Case;

/// A count may differ by 1 and another number by a tenth. Where a side has no value, for example
/// because a row says nothing inside of its limit, the cases may differ in two lines.
///
/// Without this a limit of 60 would count as tested with 1 and 1000, and could be 500.
pub(super) fn are_near(cases: [&Case; 2], judged: [&Judged; 2]) -> bool {
    let [left, right] = judged.map(amounts);
    if left.is_empty() || right.is_empty() {
        let [one, two] = cases.map(lines);
        return other(&one, &two) <= 2 && other(&two, &one) <= 2;
    }
    left.iter()
        .any(|left| right.iter().any(|right| is_near(*left, *right)))
}

fn is_near(left: Amount, right: Amount) -> bool {
    if let (Amount::Count(left), Amount::Count(right)) = (left, right) {
        return left.abs_diff(right) <= 1;
    }
    let both = left.as_number().zip(right.as_number());
    both.is_some_and(|(one, two)| (one - two).abs() <= 0.1 * one.abs().max(two.abs()))
}

fn amounts(judged: &Judged) -> Vec<Amount> {
    match &judged.outcome {
        Outcome::Found { rows, .. } => rows.iter().map(|(own, _)| own.sides.head.amount).collect(),
        Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => Vec::new(),
    }
}

/// How often each line stands in a file of the case.
fn lines(case: &Case) -> BTreeMap<(&str, &str), usize> {
    let mut lines = BTreeMap::new();
    for (path, text) in &case.files {
        for line in text.lines() {
            *lines.entry((path.as_str(), line)).or_default() += 1;
        }
    }
    lines
}

/// How many lines of `left` are not in `right`.
fn other(left: &BTreeMap<(&str, &str), usize>, right: &BTreeMap<(&str, &str), usize>) -> usize {
    let missing = |(line, count): (&(&str, &str), &usize)| {
        count.saturating_sub(right.get(line).copied().unwrap_or(0))
    };
    left.iter().map(missing).sum()
}
