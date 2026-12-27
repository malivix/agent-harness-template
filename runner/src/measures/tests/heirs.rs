//! Who takes over what a test checked: a test with nearly its name, one that calls the same, or a
//! helper that it calls now. And which tests went away with the code that they tested.

use std::collections::{BTreeMap, BTreeSet};

use super::View;
use super::facts::{SeenFile, USE};
use super::strict::Strict;
use super::unchecked::Failing;
use super::words::{RUST_FAILS, may_fail, surely_fails};
use crate::engine::Project;
use crate::engine::answer::Reason;
use crate::engine::facts::{FileRecord, NameId, Note, PathClass, SideSet};
use crate::measures::changed::changed;
use crate::measures::word_list::words_of;

/// Words in the names of tests that say nothing about one of them.
const PLAIN: &[&str] = &["test", "tests", "should", "it"];

/// What the rest of the project says about the tests of a change.
pub(super) struct Around<'a> {
    project: &'a Project,
    /// The functions of test code in which something can fail now.
    helpers: BTreeSet<NameId>,
    /// All tests and functions of test code now.
    blocks: BTreeSet<NameId>,
    /// The names of product code that sound like a check: `validate`. A test that calls one gets an
    /// answer, and nothing fails.
    product: BTreeSet<NameId>,
    /// The names of product code that the change took out of the project.
    gone: BTreeSet<NameId>,
    /// The words in the names of tests.
    words: BTreeMap<NameId, BTreeSet<String>>,
}

impl<'a> Around<'a> {
    /// `head` holds the files with test code now, and `tests` the names of the changed tests.
    pub(super) fn new(
        view: &View<'a>,
        base: &'a Project,
        head: &[SeenFile<'a>],
        tests: impl Iterator<Item = NameId>,
    ) -> Result<Self, Reason> {
        let project = view.head();
        let words = tests.map(|name| {
            let words = words_of(project.name(name));
            (name, words.filter(|own| !PLAIN.contains(&&**own)).collect())
        });
        let helpers: BTreeSet<NameId> = Failing::of(head).names().collect();
        let blocks = || head.iter().flat_map(|own| &own.blocks);
        let called = blocks()
            .flat_map(|own| uses(own.notes))
            .map(|(name, _)| name);
        let product = product(
            view,
            called.filter(|name| !helpers.contains(name)).collect(),
        )?;
        Ok(Self {
            project,
            helpers,
            blocks: blocks().map(|own| own.name).collect(),
            product,
            gone: gone(view, base)?,
            words: words.collect(),
        })
    }

    /// The text behind a number.
    pub(super) fn text(&self, name: NameId) -> &'a str {
        self.project.name(name)
    }

    /// True when a test with these notes called code that is gone.
    pub(super) fn has_lost_code(&self, notes: &[Note]) -> bool {
        !self.gone.is_empty() && uses(notes).any(|(name, _)| self.gone.contains(&name))
    }

    /// True when the text of a check names code that is gone.
    pub(super) fn names_lost_code(&self, text: Option<NameId>) -> bool {
        let text = text.filter(|_| !self.gone.is_empty());
        let text = text.map_or("", |text| self.project.name(text));
        let mut words = text.split(|sign: char| !sign.is_alphanumeric() && sign != '_');
        words.any(|word| {
            let name = self.project.find(word);
            name.is_some_and(|name| self.gone.contains(&name))
        })
    }

    /// What a test asks for by the helpers that it did not call before.
    pub(super) fn by_helpers(&self, old: &[Note], now: &[Note]) -> Option<Strict> {
        let old: BTreeSet<NameId> = uses(old).map(|(name, _)| name).collect();
        let mut new = uses(now).filter(|(name, is_outside)| *is_outside && !old.contains(name));
        let is_check = |name: NameId| {
            let is_named = || may_fail(self.project.name(name)) && !self.product.contains(&name);
            self.helpers.contains(&name) || is_named()
        };
        new.any(|(name, _)| is_check(name)).then_some(Strict::Open)
    }

    /// True when test code still has a test or a function called `name`.
    pub(super) fn has_block(&self, name: NameId) -> bool {
        self.blocks.contains(&name)
    }

    /// True when the name `now` has all words of the name `old`: a part of a split test.
    pub(super) fn is_part(&self, old: NameId, now: NameId) -> bool {
        let both = self.words.get(&old).zip(self.words.get(&now));
        both.is_some_and(|(few, all)| !few.is_empty() && few.is_subset(all))
    }

    /// True when at least half of all words of both names stand in both.
    pub(super) fn is_alike(&self, old: NameId, now: NameId) -> bool {
        let both = self.words.get(&old).zip(self.words.get(&now));
        both.is_some_and(|(one, two)| {
            let same = one.intersection(two).count();
            same > 0 && same * 2 >= one.union(two).count()
        })
    }

    /// True when a new test calls nearly all that an old one called.
    pub(super) fn calls_the_same(&self, old: &[Note], now: &[Note]) -> bool {
        let about = |notes| -> BTreeSet<NameId> {
            let names = uses(notes).map(|(name, _)| name);
            names.filter(|name| self.says_what(*name)).collect()
        };
        let old = about(old);
        let same = old.intersection(&about(now)).count();
        !old.is_empty() && same * 4 >= old.len() * 3
    }

    /// False for a call that is a part of a check, whatever is tested.
    fn says_what(&self, name: NameId) -> bool {
        let name = self.project.name(name);
        let is_matcher = name
            .strip_prefix("to")
            .is_some_and(|rest| rest.starts_with(|sign: char| sign.is_uppercase() || sign == '_'));
        !is_matcher && !may_fail(name) && !RUST_FAILS.contains(&name)
    }
}

/// What a test calls, each with whether a call stands outside of its checks.
fn uses(notes: &[Note]) -> impl Iterator<Item = (NameId, bool)> + '_ {
    let uses = notes.iter().filter(|note| note.kind == USE);
    uses.filter_map(|note| Some((note.name?, note.value == 1)))
}

/// Those of `called` that sound like a check and are functions of the product. One in a file that has
/// `test` in its path helps tests.
fn product(view: &View<'_>, mut called: BTreeSet<NameId>) -> Result<BTreeSet<NameId>, Reason> {
    let name = |own: &NameId| view.head().name(*own);
    called.retain(|own| may_fail(name(own)) && !surely_fails(name(own)));
    let mut found = BTreeSet::new();
    if called.is_empty() {
        return Ok(found);
    }
    for record in view.head().records() {
        view.work().draw(1 + record.functions.len() as u64)?;
        let file = view.sources().file(record.file);
        let is_product = file.is_some_and(|file| {
            let path = file.path.to_string_lossy().to_lowercase();
            file.class == PathClass::Product && !path.contains("test")
        });
        if is_product {
            let names = record.functions.iter().map(|own| own.name);
            found.extend(names.filter(|own| called.contains(own)));
        }
    }
    Ok(found)
}

/// The names that the product code declared at `base` and that nothing declares now.
fn gone(view: &View<'_>, base: &Project) -> Result<BTreeSet<NameId>, Reason> {
    let names = |record: &FileRecord| -> Vec<NameId> {
        let functions = record.functions.iter().map(|own| own.name);
        functions
            .chain(record.items.iter().map(|own| own.name))
            .collect()
    };
    let old = changed(view, base)
        .filter(|(file, _)| file.class == PathClass::Product && !file.side.has(SideSet::HEAD));
    let mut gone: BTreeSet<NameId> = old.flat_map(|(_, record)| names(record)).collect();
    for (_, record) in changed(view, view.head()) {
        for name in names(record) {
            gone.remove(&name);
        }
    }
    // It can stand in a file that the change left alone too.
    for record in view.head().records() {
        if gone.is_empty() {
            break;
        }
        view.work()
            .draw(1 + (record.functions.len() + record.items.len()) as u64)?;
        for name in names(record) {
            gone.remove(&name);
        }
    }
    Ok(gone)
}
