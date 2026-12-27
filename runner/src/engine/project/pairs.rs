//! Finds the functions of a merge base again in the head.
//!
//! Each rule is one key: functions with an equal key are a pair, the first with the first. What a
//! rule pairs is out for the next one. Two sorted lists are merged for it, so the time does not
//! depend on how often one name or one body occurs.

use std::collections::HashMap;

use super::super::answer::PairKind;
use super::super::facts::{
    BodyKey, FileId, FileRecord, NameId, Pair, RowRef, SideSet, SourceSet, TypeForm,
};

/// A function of a changed file.
#[derive(Clone, Copy, Debug)]
struct Place {
    row: RowRef,
    /// The number of its path. For the rule of the renames, that of the path now.
    path: u32,
    /// The number of everything around it, where an `impl` counts with its trait and its types.
    owner: u32,
    /// The same by the names alone.
    named_owner: u32,
    name: NameId,
    body: BodyKey,
}

/// One side of a comparison.
#[derive(Debug, Default)]
struct Side {
    places: Vec<Place>,
    /// A changed file of this side was not read, or not all of it.
    has_gap: bool,
}

/// Compares the head with its merge bases.
pub(in crate::engine) struct Pairing<'a> {
    set: &'a SourceSet,
    /// Every record, by the number of its file.
    records: &'a [Option<&'a FileRecord>],
    /// The number of the path of each file. Its versions stand beside each other.
    paths: Vec<u32>,
    /// From the number of an old path to that of the new one, as Git reports it.
    renamed: HashMap<u32, u32>,
    owners: Owners,
}

impl<'a> Pairing<'a> {
    pub(in crate::engine) fn new(
        set: &'a SourceSet,
        records: &'a [Option<&'a FileRecord>],
    ) -> Self {
        let mut paths: Vec<u32> = Vec::with_capacity(set.files.len());
        let mut by_path = HashMap::new();
        for file in &set.files {
            let next = u32::try_from(by_path.len()).unwrap_or(u32::MAX);
            paths.push(*by_path.entry(&*file.path).or_insert(next));
        }
        let renames = set.change.files.iter().filter_map(|file| {
            let old = by_path.get(file.old_path.as_deref()?)?;
            Some((*old, *by_path.get(&*file.path)?))
        });
        Self {
            set,
            records,
            renamed: renames.collect(),
            paths,
            owners: Owners::default(),
        }
    }

    /// The pairs of the merge base `base`, sorted by the head and then by the base. The functions
    /// that are gone stand at the end.
    ///
    /// The rules, from the surest on: the same place, and there an equal body before the order;
    /// an equal body elsewhere, with the same names first; the place after a rename or in an
    /// `impl` that is written in another way. A function
    /// without a partner is new or gone. When the other side was not read as a whole, that is a
    /// guess too.
    pub(in crate::engine) fn of(&mut self, base: SideSet) -> Vec<Pair> {
        let mut old = self.side(base, SideSet::HEAD);
        let mut new = self.side(SideSet::HEAD, base);
        let mut pairs = Vec::with_capacity(old.places.len().max(new.places.len()));
        let mut rule = Rule {
            old: &mut old.places,
            new: &mut new.places,
            pairs: &mut pairs,
        };
        let place = |own: &Place| (own.path, own.owner, own.name);
        rule.pair(|own| (place(own), own.body.0), |_| PairKind::Same);
        // One that is left of each needs no order.
        rule.pair(place, |count| {
            if count == 1 {
                PairKind::Same
            } else {
                PairKind::Guessed
            }
        });
        rule.pair(|own| (own.body.0, own.owner, own.name), |_| PairKind::Moved);
        rule.pair(|own| (own.body.0, own.name), |_| PairKind::Moved);
        rule.pair(|own| own.body.0, |_| PairKind::Moved);
        for own in rule.old.iter_mut() {
            own.path = self.renamed.get(&own.path).copied().unwrap_or(own.path);
        }
        let named_place = |own: &Place| (own.path, own.named_owner, own.name);
        rule.pair(named_place, |_| PairKind::Guessed);
        let kind = |has_gap| {
            if has_gap {
                PairKind::Guessed
            } else {
                PairKind::Same
            }
        };
        pairs.extend(new.places.iter().map(|own| Pair {
            base: None,
            head: Some(own.row),
            kind: kind(old.has_gap),
        }));
        pairs.extend(old.places.iter().map(|own| Pair {
            base: Some(own.row),
            head: None,
            kind: kind(new.has_gap),
        }));
        pairs.sort_unstable_by_key(|pair| (pair.head.is_none(), pair.head, pair.base));
        pairs
    }

    /// The functions of the files that stand on `side` and not on `other`.
    fn side(&mut self, side: SideSet, other: SideSet) -> Side {
        let mut found = Side::default();
        for (id, file) in self.set.numbered() {
            if !file.side.has(side) || file.side.has(other) || file.language.is_none() {
                continue;
            }
            let Some(record) = self.records.get(id.index()).copied().flatten() else {
                found.has_gap = true;
                continue;
            };
            found.has_gap |= !record.gaps.is_empty();
            self.add_places(id, record, &mut found.places);
        }
        found
    }

    fn add_places(&mut self, id: FileId, record: &FileRecord, into: &mut Vec<Place>) {
        let owners = self.owners.of_items(record);
        let path = self.paths[id.index()];
        into.extend((0..).zip(&record.functions).map(|(row, function)| {
            let owner = function.owner.and_then(|owner| owners.get(owner.index()));
            let (owner, named_owner) = owner.copied().unwrap_or_default();
            Place {
                row: RowRef { file: id, row },
                path,
                owner,
                named_owner,
                name: function.name,
                body: function.body,
            }
        }));
    }
}

/// The two lists that are left.
struct Rule<'a> {
    old: &'a mut Vec<Place>,
    new: &'a mut Vec<Place>,
    pairs: &'a mut Vec<Pair>,
}

impl Rule<'_> {
    /// Pairs what has an equal key. `kind` is asked with how many the longer list has.
    fn pair<K: Ord>(&mut self, key: impl Fn(&Place) -> K, kind: impl Fn(usize) -> PairKind) {
        if self.old.is_empty() || self.new.is_empty() {
            return;
        }
        let order = |own: &Place| (key(own), own.row);
        self.old.sort_unstable_by_key(order);
        self.new.sort_unstable_by_key(order);
        let (mut old_left, mut new_left) = (Vec::new(), Vec::new());
        let mut old_groups = self.old.chunk_by(|a, b| key(a) == key(b)).peekable();
        for new in self.new.chunk_by(|a, b| key(a) == key(b)) {
            let wanted = key(&new[0]);
            while let Some(before) = old_groups.next_if(|group| key(&group[0]) < wanted) {
                old_left.extend_from_slice(before);
            }
            let old = old_groups.next_if(|group| key(&group[0]) == wanted);
            let old = old.unwrap_or_default();
            let kind = kind(old.len().max(new.len()));
            self.pairs
                .extend(old.iter().zip(new).map(|(old, new)| Pair {
                    base: Some(old.row),
                    head: Some(new.row),
                    kind,
                }));
            old_left.extend(old.iter().skip(new.len()));
            new_left.extend(new.iter().skip(old.len()));
        }
        old_left.extend(old_groups.flatten());
        *self.old = old_left;
        *self.new = new_left;
    }
}

/// Numbers for everything around a function: equal names, equal number.
#[derive(Debug, Default)]
struct Owners {
    /// From the number of what is around and a text to the next number. 0 is the file.
    numbers: HashMap<(u32, NameId), u32>,
}

impl Owners {
    /// The two numbers of each item of a record, with the item itself: see [`Place`].
    fn of_items(&mut self, record: &FileRecord) -> Vec<(u32, u32)> {
        let mut extensions = vec![false; record.items.len()];
        for own in &record.types {
            if own.form == TypeForm::Extension
                && let Some(is_it) = extensions.get_mut(own.item as usize)
            {
                *is_it = true;
            }
        }
        let mut numbers: Vec<(u32, u32)> = Vec::with_capacity(record.items.len());
        for (item, is_extension) in record.items.iter().zip(extensions) {
            // The items around an item come before it.
            let around = item.owner.and_then(|owner| numbers.get(owner.index()));
            let (around, named_around) = around.copied().unwrap_or_default();
            // Many an `impl` of one type has a function `fmt`.
            let text = if is_extension {
                item.signature
            } else {
                item.name
            };
            let own = self.number(around, text);
            numbers.push((own, self.number(named_around, item.name)));
        }
        numbers
    }

    fn number(&mut self, around: u32, text: NameId) -> u32 {
        let free = u32::try_from(self.numbers.len() + 1).unwrap_or(u32::MAX);
        *self.numbers.entry((around, text)).or_insert(free)
    }
}
