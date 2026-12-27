//! The row `weakened-tests`: a check or a test that is surely lost, and a new skip.
//!
//! All changed files are one pool, so what moved is no finding, and neither is a test with a new
//! name and the same body. For the same reason a test can lose a check unseen when the change
//! adds the same text elsewhere.
//!
//! A check is lost only when nothing that is new in its test is as strict. A test is gone only when
//! no new test took it over (see [`heirs`](super::heirs)) and the code that it tested still stands.

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::sync::Arc;

use super::super::changed::moves;
use super::facts::{ALWAYS, CHECK, OTHERS, SKIP, SOMETIMES, Seen, SeenFile, files};
use super::heirs::Around;
use super::reader::Role;
use super::strict::Strict;
use super::{Answers, MeasureId, View};
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason, Sides, Value};
use crate::engine::facts::{ChangeStatus, NameId, Note, SideSet};
use crate::trailers;

pub(super) const ROW: MeasureId = MeasureId("weakened-tests");

/// The trailer of a commit that says why a test changed.
const TRAILER: &str = "Test-change";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Test,
    Check,
    Skip,
}

/// Something that a side of the change proves.
#[derive(Clone, Copy, Debug)]
struct Proof<'a> {
    kind: Kind,
    /// Its path now, also for the old side of a renamed file.
    path: &'a Arc<Path>,
    test: NameId,
    /// The file is gone, so all that it lost is one finding.
    has_no_file: bool,
    /// It stands in a test that never runs, so it takes nothing over from another test.
    is_off: bool,
    /// The [`Strict`] key of a check, or the number of the mark of a skip that has a condition. Else 0.
    key: i64,
    /// The text of a check or a skip.
    text: Option<NameId>,
    /// The hash of the body of a test.
    body: Option<i64>,
    line: u32,
    /// The notes of its test.
    notes: &'a [Note],
}

/// Where a test stands.
type At<'a> = (&'a Arc<Path>, NameId);

impl<'a> Proof<'a> {
    fn at(&self) -> At<'a> {
        (self.path, self.test)
    }

    fn strict(&self) -> Strict {
        Strict::of_key(self.key)
    }
}

/// What is lost in one test, in the code beside the tests, or with a whole file.
type Group<'a> = (&'a Arc<Path>, Option<NameId>, Kind);

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = view.bases()?;
    view.change()?;
    let head = files(view, view.head().records())?;
    let mut lost = Vec::new();
    let mut doubts = Vec::new();
    for (at, base) in bases.iter().enumerate() {
        let base_side = SideSet::base(at);
        let old = files(view, base.records())?;
        let before = proofs(view, &old, SideSet::HEAD, None);
        let after = proofs(view, &head, base_side, Some(&Ran::of(&old)));
        view.work().draw((before.len() + after.len()) as u64)?;
        if at == 0 {
            let tests = before.iter().chain(&after);
            out.looked(
                ROW,
                tests.filter(|own| own.kind == Kind::Test).count() as u64,
            );
        }
        let now = Now::of(&before, &after);
        let names = before.iter().chain(&after).map(|own| own.test);
        let around = Around::new(view, base, &head, names)?;
        let own: BTreeMap<_, _> = compared((&before, &after), &now, &around)
            .into_iter()
            .map(|(group, proofs)| (group, text(view.head(), group, &proofs, &now)))
            .collect();
        lost.push(own);
        doubts.push(doubt(view, &head, base_side));
    }
    let Some((first, others)) = lost.split_first() else {
        return Ok(());
    };
    let reason = reason(view)?;
    for (group, told) in first {
        let mut place = Place {
            path: Some(Arc::clone(group.0)),
            ..Place::project()
        };
        place.lines = told.line.map(LineRange::one);
        if let Some(test) = group.1 {
            place = place.named(view.head().name(test));
        }
        let mut finding = Finding::new(place, format!("{}{reason}", told.text));
        finding.sides = Sides::head(Value::count(told.count));
        // What another merge base lacks too came from there and not from this change.
        let elsewhere = others.iter().map(|other| !other.contains_key(group));
        let matches = std::iter::once(false).chain(elsewhere).zip(&doubts);
        finding.at_base = matches
            .map(|(is_there, doubt)| match doubt {
                Some(gap) => BaseMatch::NotKnown(gap.clone()),
                None => BaseMatch::from(is_there),
            })
            .collect();
        out.finding(ROW, finding);
    }
    Ok(())
}

/// A changed file of the head that was not read as a whole. What seems lost can stand in it.
fn doubt(view: &View<'_>, head: &[SeenFile<'_>], base: SideSet) -> Option<Gap> {
    let mut changed = view.sources().numbered().filter(|(_, file)| {
        let is_changed = file.side.has(SideSet::HEAD) && !file.side.has(base);
        is_changed && file.language.is_some()
    });
    changed.find_map(|(id, file)| {
        let gap = || Some(Gap::file(&file.path, Reason::PartUnread));
        let Some(record) = view.head().record(id) else {
            return gap();
        };
        // With several merge bases a file can be whole for one of them only.
        let seen = head.binary_search_by_key(&id, |own| own.id);
        match seen {
            Ok(at) if !head[at].is_whole => gap(),
            Ok(_) | Err(_) => record.gaps.first().cloned(),
        }
    })
}

/// By what a test or a helper is known again: as it was, with a new name, or with a new body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Id {
    Both(NameId, Option<i64>),
    Body(i64),
    Name(NameId),
}

/// The closest one first.
fn ids(block: &Seen<'_>) -> impl Iterator<Item = Id> {
    let body = block.body();
    let both = std::iter::once(Id::Both(block.name, body));
    both.chain(body.map(Id::Body)).chain([Id::Name(block.name)])
}

/// The tests and helpers of the changed files that ran before the change, and the marks of the
/// skips that they had.
#[derive(Debug, Default)]
struct Ran {
    all: BTreeSet<Id>,
    marks: BTreeSet<(Id, i64)>,
    /// The marks of the skips with a condition.
    conditions: BTreeMap<Id, BTreeSet<i64>>,
}

impl Ran {
    fn of(old: &[SeenFile<'_>]) -> Self {
        let mut ran = Self::default();
        for own in old.iter().filter(|own| !own.file.side.has(SideSet::HEAD)) {
            for (block, is_off) in with_state(&own.blocks) {
                if !is_off && block.role != Role::Group {
                    ran.all.extend(ids(block));
                }
                let conditions = block.of(SKIP).filter(|mark| mark.value == SOMETIMES);
                let conditions: BTreeSet<i64> = conditions.map(key).collect();
                for id in ids(block).filter(|_| !conditions.is_empty()) {
                    ran.conditions.entry(id).or_default().extend(&conditions);
                }
                for mark in block.of(SKIP) {
                    ran.marks.extend(ids(block).map(|id| (id, key(mark))));
                }
            }
        }
        ran
    }

    /// True when `block` ran, and without a skip with this key. `None` when it is new.
    fn knows(&self, block: &Seen<'_>, key: Option<i64>) -> Option<bool> {
        ids(block).find_map(|id| {
            let had = key.is_some_and(|key| self.marks.contains(&(id, key)));
            (had || self.all.contains(&id)).then_some(!had)
        })
    }

    /// True when the skip `mark` with a condition stands for one that `block` no longer has. Whether
    /// it stops more than that one is not known.
    fn is_reworded(&self, block: &Seen<'_>, mark: &Note) -> bool {
        let Some(old) = ids(block).find_map(|id| self.conditions.get(&id)) else {
            return false;
        };
        let now = block.of(SKIP).filter(|own| own.value == SOMETIMES).map(key);
        let now: BTreeSet<i64> = now.collect();
        let place = now.difference(old).position(|own| *own == key(mark));
        place.is_some_and(|place| place < old.difference(&now).count())
    }

    /// True when the skip `mark` at the block `at` stops something that ran. A new test for one
    /// system stops nothing.
    fn is_stopped(&self, blocks: &[Seen<'_>], at: usize, mark: &Note) -> bool {
        if mark.value == SOMETIMES && self.is_reworded(&blocks[at], mark) {
            return false;
        }
        let key = Some(key(mark));
        self.knows(&blocks[at], key).unwrap_or_else(|| {
            let inside = blocks.iter().skip(at + 1).take(blocks[at].inside());
            inside
                .into_iter()
                .any(|own| self.knows(own, key) == Some(true))
        })
    }
}

/// What makes two skips equal. The reason in `#[ignore = "slow"]` does not.
fn key(mark: &Note) -> i64 {
    let name = mark.name.filter(|_| mark.value != ALWAYS);
    name.map_or(0, |name| i64::from(name.number()))
}

/// The blocks of a file, each with whether it never runs, by its own skip or by one around it.
fn with_state<'a, 'b>(blocks: &'b [Seen<'a>]) -> impl Iterator<Item = (&'b Seen<'a>, bool)> {
    let mut end = 0;
    blocks.iter().enumerate().map(move |(at, block)| {
        if block.of(SKIP).any(|mark| mark.value == ALWAYS) {
            end = end.max(at + block.inside() + 1);
        }
        (block, at < end)
    })
}

/// What the files prove that do not stand on the side `other` as well. A skip counts only with
/// what `ran` before.
fn proofs<'a>(
    view: &View<'a>,
    all: &[SeenFile<'a>],
    other: SideSet,
    ran: Option<&Ran>,
) -> Vec<Proof<'a>> {
    let changes = &view.sources().change.files;
    let renamed: BTreeMap<&Path, &Arc<Path>> = moves(view.sources()).collect();
    let gone = changes
        .iter()
        .filter(|file| file.status == ChangeStatus::Deleted);
    let gone: BTreeSet<&Path> = gone.map(|file| &*file.path).collect();
    let mut found = Vec::new();
    for own in all {
        if own.file.side.has(other) || !own.file.class.may_get_finding() {
            continue;
        }
        let is_old = other == SideSet::HEAD;
        let path = renamed.get(&*own.file.path).filter(|_| is_old);
        let path = path.copied().unwrap_or(&own.file.path);
        // `it.only` in a new test stops the others, so one answer holds for the file.
        let has_run = LazyCell::new(|| {
            let knows = |old: &Ran| own.blocks.iter().any(|own| old.knows(own, None).is_some());
            ran.is_some_and(knows)
        });
        for (at, (block, is_off)) in with_state(&own.blocks).enumerate() {
            let proof = Proof {
                kind: Kind::Test,
                path,
                test: block.name,
                has_no_file: gone.contains(&**path),
                is_off,
                key: 0,
                text: None,
                body: block.body(),
                line: block.line,
                notes: block.notes,
            };
            found.extend((block.role == Role::Test).then_some(proof));
            found.extend(block.of(CHECK).map(|note| Proof {
                kind: Kind::Check,
                key: note.value,
                text: note.name,
                line: note.line,
                ..proof
            }));
            let stops = |note: &&Note| {
                let stops = |old: &Ran| old.is_stopped(&own.blocks, at, note);
                ran.is_some_and(stops) || (note.value == OTHERS && *has_run)
            };
            found.extend(block.of(SKIP).filter(stops).map(|note| Proof {
                kind: Kind::Skip,
                key: key(note),
                text: note.name,
                line: note.line,
                ..proof
            }));
        }
    }
    found
}

/// What `new` surely no longer proves, and its new skips, test by test. A test that is gone says it
/// all, so its checks are not listed.
fn compared<'a>(
    (old, new): (&[Proof<'a>], &[Proof<'a>]),
    now: &Now<'a>,
    around: &Around<'a>,
) -> BTreeMap<Group<'a>, Vec<Proof<'a>>> {
    let of = |all: &[Proof<'a>], kind: Kind| -> Vec<Proof<'a>> {
        all.iter().filter(|own| own.kind == kind).copied().collect()
    };
    let mut missed = left(&of(old, Kind::Check), &of(new, Kind::Check));
    let moved = moved(&of(old, Kind::Check), &missed);
    missed.retain(|own| own.strict() != Strict::Panic && !around.names_lost_code(own.text));
    let heirs = Heirs::of((&of(old, Kind::Test), &of(new, Kind::Test)), around);
    let tested: BTreeSet<At<'a>> = of(old, Kind::Test).iter().map(Proof::at).collect();
    let mut open: BTreeMap<At<'a>, Vec<Proof<'a>>> = BTreeMap::new();
    missed.retain(|own| !heirs.twins.contains(&own.at()));
    for own in missed {
        let heirs = heirs.all.get(&own.at()).map_or(&[][..], |all| all);
        let asked = heirs.iter().flat_map(|heir| {
            let before = if heir.at() == own.at() || heirs.len() == 1 {
                own.notes
            } else {
                &[]
            };
            now.asks(heir, before, around)
        });
        let is_guarded = || {
            let is_guard = own.strict() == Strict::Guard;
            is_guard && heirs.iter().any(|heir| now.checked.contains(&heir.at()))
        };
        // Code beside the tests has no heirs and is compared with itself.
        let beside = now.new.get(&own.at()).filter(|_| heirs.is_empty());
        let beside = beside.into_iter().flatten().map(Proof::strict);
        let is_covered = asked
            .chain(beside)
            .any(|strict| strict.covers(own.strict()));
        let is_void = || {
            heirs
                .iter()
                .any(|heir| now.is_void(heir.at(), &own, around))
        };
        // A helper that is gone and only looked whether its own steps worked.
        let is_set_up = || {
            let is_guard = own.strict() == Strict::Guard;
            is_guard
                && heirs.is_empty()
                && !tested.contains(&own.at())
                && !around.has_block(own.test)
        };
        if (!is_covered && !is_guarded() && !is_set_up()) || is_void() {
            open.entry(own.at()).or_default().push(own);
        }
    }
    let mut lost = of(new, Kind::Skip);
    let tests = of(old, Kind::Test).into_iter();
    for test in tests.filter(|test| !heirs.twins.contains(&test.at())) {
        let heirs = heirs.all.get(&test.at()).map_or(&[][..], |all| all);
        // Two tests can have one name. What is lost in them is said once.
        let own_checks = open.remove(&test.at());
        match (heirs, own_checks) {
            ([], _) if !around.has_lost_code(test.notes) && !moved.contains(&test.at()) => {
                lost.push(test);
            }
            ([], _) | (_, None) => {}
            ([heir], Some(checks)) => lost.extend(checks.into_iter().map(|own| Proof {
                path: heir.path,
                test: heir.test,
                has_no_file: false,
                ..own
            })),
            // No single part of it is the test that lost something.
            ([first, ..], Some(checks)) if first.at() == test.at() => lost.extend(checks),
            (_, Some(_)) => lost.push(test),
        }
    }
    // What stood beside the tests.
    lost.extend(open.into_values().flatten());
    let mut groups: BTreeMap<Group<'a>, Vec<Proof<'a>>> = BTreeMap::new();
    for own in lost {
        let test = (!own.has_no_file).then_some(own.test);
        groups
            .entry((own.path, test, own.kind))
            .or_default()
            .push(own);
    }
    groups
}

/// The new versions of each changed test: itself, one with a new place, name or body, or those that
/// took it over.
#[derive(Debug, Default)]
struct Heirs<'a> {
    all: BTreeMap<At<'a>, Vec<Proof<'a>>>,
    /// The lost tests that stand with the same body in another file that the change also touched.
    twins: BTreeSet<At<'a>>,
}

impl<'a> Heirs<'a> {
    fn of((old, new): (&[Proof<'a>], &[Proof<'a>]), around: &Around<'a>) -> Self {
        let mut found = Self::default();
        // What is left on both sides: a test that moved keeps its name, and one with a new name keeps
        // its body.
        let (gone, added) = found.pair(old, new, Proof::at);
        let (gone, added) = found.pair(&gone, &added, |own| own.test);
        let (gone, mut added) = found.pair(&gone, &added, |own| own.body);
        added.retain(|own| !own.is_off);
        for test in &gone {
            let heirs = added.iter().filter(|now| {
                let is_alike =
                    around.is_alike(test.test, now.test) || around.is_part(test.test, now.test);
                let is_same = || around.calls_the_same(test.notes, now.notes);
                if test.path == now.path {
                    is_alike || is_same()
                } else {
                    is_alike && is_same()
                }
            });
            let heirs: Vec<_> = heirs.copied().collect();
            let is_twin =
                |now: &Proof<'a>| now.body.is_some() && now.body == test.body && !now.is_off;
            if heirs.is_empty() && new.iter().any(is_twin) {
                found.twins.insert(test.at());
            }
            if !heirs.is_empty() {
                found.all.entry(test.at()).or_default().extend(heirs);
            }
        }
        // A part of a test that stays can have a name of its own.
        for (at, heirs) in &mut found.all {
            let is_part = |now: &&Proof<'a>| {
                now.path == at.0 && now.test != at.1 && around.is_part(at.1, now.test)
            };
            if heirs.iter().any(|own| own.at() == *at) {
                heirs.extend(added.iter().filter(is_part));
            }
        }
        found
    }

    /// Notes the pairs with an equal key, one for one, and gives back what is left on both sides.
    fn pair<K: Ord>(
        &mut self,
        old: &[Proof<'a>],
        new: &[Proof<'a>],
        key: impl Fn(&Proof<'a>) -> K,
    ) -> (Vec<Proof<'a>>, Vec<Proof<'a>>) {
        let mut pool: BTreeMap<K, VecDeque<Proof<'a>>> = BTreeMap::new();
        for own in new {
            pool.entry(key(own)).or_default().push_back(*own);
        }
        let mut left = Vec::new();
        for own in old {
            match pool.get_mut(&key(own)).and_then(VecDeque::pop_front) {
                Some(now) => self.all.entry(own.at()).or_default().push(now),
                None => left.push(*own),
            }
        }
        (left, pool.into_values().flatten().collect())
    }
}

/// Those of `from` without an equal in `to`, one for one. An equal in the same test comes first,
/// so a test that did not change loses nothing to another one.
fn left<'a>(from: &[Proof<'a>], to: &[Proof<'a>]) -> Vec<Proof<'a>> {
    let near = |own: &Proof<'a>| (own.path, own.test, own.key);
    let rest = unpaired(from, to, near);
    let mut others = unpaired(to, from, near);
    others.retain(|own| !own.is_off);
    unpaired(&rest, &others, |own| own.key)
}

/// The tests with at least two different checks of which each stands in a new place. One alone can be
/// the same by chance, such as that of a status.
fn moved<'a>(checks: &[Proof<'a>], missed: &[Proof<'a>]) -> BTreeSet<At<'a>> {
    let mut found: BTreeMap<At<'a>, BTreeSet<i64>> = BTreeMap::new();
    for own in checks.iter().filter(|own| own.strict() > Strict::Guard) {
        found.entry(own.at()).or_default().insert(own.key);
    }
    let missed: BTreeSet<At<'a>> = missed.iter().map(Proof::at).collect();
    let found = found
        .into_iter()
        .filter(|(at, keys)| keys.len() > 1 && !missed.contains(at));
    found.map(|(at, _)| at).collect()
}

/// Those of `from` for which `to` has no partner with an equal key left.
fn unpaired<'a, K: Ord>(
    from: &[Proof<'a>],
    to: &[Proof<'a>],
    key: impl Fn(&Proof<'a>) -> K,
) -> Vec<Proof<'a>> {
    let mut pool: BTreeMap<K, usize> = BTreeMap::new();
    for own in to {
        *pool.entry(key(own)).or_default() += 1;
    }
    let is_left = |own: &&Proof<'a>| match pool.get_mut(&key(own)) {
        Some(count) if *count > 0 => {
            *count -= 1;
            false
        }
        Some(_) | None => true,
    };
    from.iter().filter(is_left).copied().collect()
}

struct Told {
    text: String,
    /// The line of the test now.
    line: Option<u32>,
    count: u64,
}

/// What stands in the tests now.
#[derive(Debug, Default)]
struct Now<'a> {
    /// The line of each test.
    lines: BTreeMap<At<'a>, u32>,
    /// The checks that are new in a test.
    new: BTreeMap<At<'a>, Vec<Proof<'a>>>,
    /// The tests with a check that asks for something.
    checked: BTreeSet<At<'a>>,
}

impl<'a> Now<'a> {
    fn of(old: &[Proof<'a>], new: &[Proof<'a>]) -> Self {
        let mut now = Self::default();
        for own in new.iter().filter(|own| own.kind == Kind::Test) {
            now.lines.entry(own.at()).or_insert(own.line);
        }
        let checks = new.iter().filter(|own| own.kind == Kind::Check);
        let checked = checks.filter(|own| own.strict() > Strict::Panic);
        now.checked = checked.map(Proof::at).collect();
        let added = unpaired(new, old, |own| (own.kind, own.path, own.test, own.key));
        for own in added.into_iter().filter(|own| own.kind == Kind::Check) {
            now.new.entry(own.at()).or_default().push(own);
        }
        now
    }

    /// True when a check that passes for every value ends as `old` did: `toThrow()` of a value and no
    /// longer of a function.
    fn is_void(&self, test: At<'a>, old: &Proof<'a>, around: &Around<'a>) -> bool {
        let end = |own: &Proof<'a>| {
            let text = own.text.map_or("", |text| around.text(text));
            text.rsplit_once(").").map(|(_, end)| end)
        };
        let mut new = self.new.get(&test).into_iter().flatten();
        let wanted = end(old);
        wanted.is_some() && new.any(|own| own.strict() == Strict::Nothing && end(own) == wanted)
    }

    /// How strict each new check of `test` is, also in a helper that a test with the notes `old` did
    /// not call.
    fn asks(
        &self,
        test: &Proof<'a>,
        old: &[Note],
        around: &Around<'a>,
    ) -> impl Iterator<Item = Strict> {
        let checks = self.new.get(&test.at()).into_iter().flatten();
        let helpers = around.by_helpers(old, test.notes);
        checks.map(Proof::strict).chain(helpers)
    }
}

fn text(project: &Project, group: Group<'_>, proofs: &[Proof<'_>], now: &Now<'_>) -> Told {
    let (path, test, kind) = group;
    let first = proofs.first();
    let shown = |own: Option<&Proof<'_>>| {
        let text = own.and_then(|own| own.text);
        text.map_or("", |text| project.name(text))
    };
    let more = match proofs.len() {
        0 | 1 => String::new(),
        count => format!(" and {} more", count - 1),
    };
    let key = test.map(|test| (path, test));
    let mut line = None;
    let text = match (kind, key) {
        (Kind::Test, Some(_)) => "the test is gone".to_owned(),
        (Kind::Test, None) => {
            let name = first.map_or("", |own| project.name(own.test));
            format!("the file is gone with the test `{name}`{more}")
        }
        (Kind::Skip, _) => {
            line = first.map(|own| own.line);
            format!("it has the new skip `{}`{more}", shown(first))
        }
        (Kind::Check, None) => format!("the file is gone with `{}`{more}", shown(first)),
        (Kind::Check, Some(key)) => {
            line = now.lines.get(&key).copied();
            let lost = shown(first);
            let new = now.new.get(&key).into_iter().flatten();
            // The first of the weakest ones.
            let new = new.min_by_key(|own| own.strict());
            match new {
                Some(new) => format!("`{lost}` became `{}`{more}", shown(Some(new))),
                None => format!("it no longer has `{lost}`{more}"),
            }
        }
    };
    Told {
        text,
        line,
        count: proofs.len() as u64,
    }
}

/// What the commits of the change say about it, in the words of the last one that says something.
fn reason(view: &View<'_>) -> Result<String, Reason> {
    let commits = view.change()?.commits.iter();
    let mut reasons = commits.flat_map(|commit| trailers::find(&commit.message, TRAILER));
    let reason = reasons.find(|reason| trailers::meets_rules(reason));
    Ok(reason.map_or_else(String::new, |reason| {
        format!(". The reason given: {reason}")
    }))
}
