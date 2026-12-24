//! Pairs the tests and helpers of the merge base with those of the head, and finds what got
//! weaker.
//!
//! An item matches by file and name. Several head items with one key are each compared, and
//! more of them at the head than at the merge base is a finding. An item no key matches can
//! pair with one head item of a new key that has the same function name and body hash: a move.
//! Failing that, it pairs with one head item of a new key in the same file, of the same kind and
//! with the same body hash: a rename, which counts as a move. Each head item stands for one move.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::inventory::{ItemKind, TestItem};
use super::{FIX, QM, QM_EARLY_EXIT};
use crate::record::Finding;

mod matched;
pub use matched::Matched;

/// A test that moved, by its name at the merge base and at the head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    /// The package at the merge base.
    pub from_package: String,
    /// The package at the head.
    pub to_package: String,
    /// The name at the merge base, as in `tests::adds`.
    pub from: String,
    /// The name at the head.
    pub to: String,
}

type Key<'a> = (&'a Path, &'a str);

fn key(item: &TestItem) -> Key<'_> {
    (item.path.as_path(), item.name.as_str())
}

fn finding(qm: &str, item: &TestItem, message: String) -> Finding {
    Finding {
        qm: qm.to_owned(),
        path: Some(item.path.clone()),
        line: item.line,
        value: None,
        limit: None,
        message,
        fix: FIX.to_owned(),
    }
}

/// Compares the merge-base items with the head items.
#[must_use]
pub fn compare(base: &[TestItem], head: &[TestItem]) -> Matched {
    let mut old_by_key: BTreeMap<Key<'_>, Vec<&TestItem>> = BTreeMap::new();
    let mut order: Vec<Key<'_>> = Vec::new();
    for item in base {
        let entry = old_by_key.entry(key(item)).or_default();
        if entry.is_empty() {
            order.push(key(item));
        }
        entry.push(item);
    }
    let mut new_by_key: BTreeMap<Key<'_>, Vec<&TestItem>> = BTreeMap::new();
    for item in head {
        if old_by_key.contains_key(&key(item)) {
            new_by_key.entry(key(item)).or_default().push(item);
        }
    }
    let mut pool = Pool::new(head, |item| !old_by_key.contains_key(&key(item)));
    // Decide which moves can explain a missing test before taking any candidates.
    let mut matched = Matched::default();
    if !pool.moves.is_empty() {
        let missing = Pool::new(base, |item| !new_by_key.contains_key(&key(item)));
        matched.moves = missing.confirmed_moves(&pool);
    }
    for name in order {
        let olds = old_by_key.get(&name).map_or(&[][..], Vec::as_slice);
        let news = new_by_key.get(&name).map_or(&[][..], Vec::as_slice);
        if let (Some(first), Some(second)) = (olds.first(), news.get(1))
            && news.len() > olds.len()
        {
            matched.findings.push(finding(
                QM,
                second,
                format!(
                    "{} {} is defined {} times at the head and {} at the merge base",
                    first.kind.label(),
                    first.name,
                    news.len(),
                    olds.len()
                ),
            ));
        }
        for (index, new) in news.iter().enumerate() {
            if let Some(old) = olds.get(index).or(olds.first()) {
                matched.findings.extend(weakened(old, new));
            }
        }
        for old in olds.iter().skip(news.len()) {
            let moved = pool.take(old);
            if let Some(new) = moved {
                matched.findings.extend(weakened(old, new));
            } else if old.kind == ItemKind::Test || !old.assertions.is_empty() {
                matched.findings.push(removed(old));
            }
        }
    }
    matched
}

/// Candidates from one revision. Each item pairs at most once.
struct Pool<'a> {
    items: &'a [TestItem],
    /// By kind, function name and body hash: a move.
    moves: BTreeMap<(ItemKind, String, u64), Vec<usize>>,
    /// By file, kind and body hash: a rename in the same file.
    renames: BTreeMap<(PathBuf, ItemKind, u64), Vec<usize>>,
    used: Vec<bool>,
}

impl<'a> Pool<'a> {
    fn new(items: &'a [TestItem], selected: impl Fn(&TestItem) -> bool) -> Self {
        let mut pool = Self {
            items,
            moves: BTreeMap::new(),
            renames: BTreeMap::new(),
            used: vec![false; items.len()],
        };
        for (index, item) in items.iter().enumerate().rev() {
            if selected(item) {
                pool.moves
                    .entry((item.kind, item.function().to_owned(), item.body_hash))
                    .or_default()
                    .push(index);
                pool.renames
                    .entry((item.path.clone(), item.kind, item.body_hash))
                    .or_default()
                    .push(index);
            }
        }
        pool
    }

    /// A matching name or a rename in one file must lead to the same single item.
    fn unique_index(&self, item: &TestItem) -> Option<usize> {
        let moved = self
            .moves
            .get(&(item.kind, item.function().to_owned(), item.body_hash))
            .map_or(&[][..], Vec::as_slice);
        let renamed = self
            .renames
            .get(&(item.path.clone(), item.kind, item.body_hash))
            .map_or(&[][..], Vec::as_slice);
        match (moved, renamed) {
            ([one], []) | ([], [one]) => Some(*one),
            ([one], [other]) if one == other => Some(*one),
            _ => None,
        }
    }

    /// The source comparison can pair duplicate bodies. A listing needs proof in both directions.
    fn confirmed_moves(&self, added: &Pool<'_>) -> Vec<Move> {
        let mut moves = Vec::new();
        for &index in self.moves.values().flatten() {
            if let Some(old) = self.items.get(index)
                && old.kind == ItemKind::Test
                && !old.ignored
                && let Some(destination) = added.unique_index(old)
                && let Some(new) = added.items.get(destination)
                && !new.ignored
                && self.unique_index(new) == Some(index)
            {
                moves.push(Move {
                    from_package: old.package.clone(),
                    to_package: new.package.clone(),
                    from: old.name.clone(),
                    to: new.name.clone(),
                });
            }
        }
        moves
    }

    /// The head item `old` moved to: a move first, then a rename.
    fn take(&mut self, old: &TestItem) -> Option<&'a TestItem> {
        let moved = self
            .moves
            .get_mut(&(old.kind, old.function().to_owned(), old.body_hash))
            .and_then(|list| next_unused(list, &mut self.used));
        let index = moved.or_else(|| {
            self.renames
                .get_mut(&(old.path.clone(), old.kind, old.body_hash))
                .and_then(|list| next_unused(list, &mut self.used))
        })?;
        self.items.get(index)
    }
}

/// Pops indexes off `list` until one is unused, and marks it used.
fn next_unused(list: &mut Vec<usize>, used: &mut [bool]) -> Option<usize> {
    while let Some(index) = list.pop() {
        if let Some(slot) = used.get_mut(index)
            && !*slot
        {
            *slot = true;
            return Some(index);
        }
    }
    None
}

fn removed(old: &TestItem) -> Finding {
    let message = match old.kind {
        ItemKind::Test => format!("test {} was removed", old.name),
        ItemKind::Helper => format!(
            "helper {}, which held {} assertions, was removed",
            old.name,
            old.assertions.len()
        ),
    };
    // The merge-base line would point at another item in the head file.
    let mut found = finding(QM, old, message);
    found.line = None;
    found
}

/// How much of an assertion a finding shows.
const ASSERTION_SHOWN: usize = 120;

/// The first assertion of `old` that `new` does not have. An agent that edits the expected
/// value to match wrong code leaves the count as it was.
fn changed_assertion<'a>(old: &'a TestItem, new: &TestItem) -> Option<&'a String> {
    let mut left: Vec<&String> = new.assertions.iter().collect();
    old.assertions.iter().find(|text| {
        let place = left.iter().position(|other| other == text);
        place.map(|index| left.swap_remove(index)).is_none()
    })
}

/// The findings of one item that exists at both ends. A helper is compared by its
/// assertions only, and a test that became a helper lost its test attribute.
fn weakened(old: &TestItem, new: &TestItem) -> Vec<Finding> {
    let mut findings = Vec::new();
    let (before, after) = (old.assertions.len(), new.assertions.len());
    if after < before {
        let mut found = finding(
            QM,
            new,
            format!(
                "{} {} went from {before} assertions to {after}",
                new.kind.label(),
                new.name,
            ),
        );
        found.value = Some(after.to_string());
        found.limit = Some(before.to_string());
        findings.push(found);
    } else if let Some(gone) = changed_assertion(old, new) {
        let text: String = gone.chars().take(ASSERTION_SHOWN).collect();
        findings.push(finding(
            QM,
            new,
            format!(
                "{} {} no longer asserts `{text}`",
                new.kind.label(),
                new.name
            ),
        ));
    }
    if new.kind == ItemKind::Helper {
        if old.kind != ItemKind::Helper {
            findings.push(finding(
                QM,
                new,
                format!("test {} lost its test attribute", new.name),
            ));
        }
        return findings;
    }
    if new.ignored && !old.ignored {
        findings.push(finding(
            QM,
            new,
            format!("test {} gained an attribute that skips it", new.name),
        ));
    }
    if new.early_exit && !old.early_exit {
        findings.push(finding(
            QM_EARLY_EXIT,
            new,
            format!(
                "test {} gained a return or ? before its first assertion",
                new.name
            ),
        ));
    }
    findings
}
