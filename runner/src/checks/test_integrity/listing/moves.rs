//! Match a source move to a change in the tests that actually run.

use std::collections::{BTreeMap, BTreeSet};

use super::{Listed, Move};

/// Package and test name. A binary change alone does not remove a test.
type Test<'a> = (&'a str, &'a str);

/// A file module can add a prefix to a syntax name. Keep only unambiguous suffixes.
fn unique_suffixes<'a>(
    tests: impl Iterator<Item = Test<'a>>,
) -> BTreeMap<Test<'a>, Option<Test<'a>>> {
    let mut index = BTreeMap::new();
    for (package, name) in tests {
        let suffixes = std::iter::successors(Some(name), |part| {
            part.split_once("::").map(|(_, rest)| rest)
        });
        for suffix in suffixes {
            index
                .entry((package, suffix))
                .and_modify(|value| *value = None)
                .or_insert(Some((package, name)));
        }
    }
    index
}

/// Require a missing source and a new destination. A shared destination proves neither move.
pub(super) fn confirmed<'a>(
    base: &'a BTreeSet<Listed>,
    head: &BTreeSet<Test<'a>>,
    moves: &[Move],
) -> BTreeSet<Test<'a>> {
    if moves.is_empty() {
        return BTreeSet::new();
    }
    let base: BTreeSet<_> = base.iter().map(Listed::identity).collect();
    // A generated test can keep the old name after the original test moved.
    // Check suffix uniqueness before excluding names that run on both revisions.
    let before = unique_suffixes(base.iter().copied());
    let after = unique_suffixes(head.iter().copied());
    let mut claims = BTreeMap::new();
    let mut destinations = BTreeMap::new();
    for item in moves {
        let old = (item.from_package.as_str(), item.from.as_str());
        let new = (item.to_package.as_str(), item.to.as_str());
        if let Some(&Some(from)) = before.get(&old)
            && !head.contains(&from)
            && let Some(&Some(to)) = after.get(&new)
            && !base.contains(&to)
        {
            *claims.entry(to).or_insert(0_usize) += 1;
            destinations
                .entry(from)
                .and_modify(|value| *value = None)
                .or_insert(Some(to));
        }
    }
    destinations
        .into_iter()
        .filter_map(|(from, to)| (claims.get(&to?) == Some(&1)).then_some(from))
        .collect()
}
