//! The row `weakened-tests`: a check or a test that is gone, and a new skip.
//!
//! All changed files are one pool, so what moved is no finding, and neither is a test with a new
//! name and the same body. For the same reason a test can lose a check unseen when the change
//! adds the same text elsewhere.

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use super::facts::{ALWAYS, CHECK, OTHERS, SKIP, Seen, SeenFile, files};
use super::reader::Role;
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
    /// The hash of a check, or the number of the mark of a skip that has a condition. Else 0.
    key: i64,
    /// The text of a check or a skip.
    text: Option<NameId>,
    /// The hash of the body of a test.
    body: Option<i64>,
    line: u32,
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
        let own: BTreeMap<_, _> = compared(&before, &after)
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
}

impl Ran {
    fn of(old: &[SeenFile<'_>]) -> Self {
        let mut ran = Self::default();
        for own in old.iter().filter(|own| !own.file.side.has(SideSet::HEAD)) {
            for (block, is_off) in with_state(&own.blocks) {
                if !is_off && block.role != Role::Group {
                    ran.all.extend(ids(block));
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

    /// True when the skip `mark` at the block `at` stops something that ran. A new test for one
    /// system stops nothing.
    fn is_stopped(&self, blocks: &[Seen<'_>], at: usize, mark: &Note) -> bool {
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
    let renamed: BTreeMap<&Path, &Arc<Path>> = changes
        .iter()
        .filter_map(|file| Some((file.old_path.as_deref()?, &file.path)))
        .collect();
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

/// What `new` no longer proves, and its new skips, test by test. A test that is gone says it all,
/// so its checks are not listed.
fn compared<'a>(old: &[Proof<'a>], new: &[Proof<'a>]) -> BTreeMap<Group<'a>, Vec<Proof<'a>>> {
    let of = |all: &[Proof<'a>], kind: Kind| -> Vec<Proof<'a>> {
        all.iter().filter(|own| own.kind == kind).copied().collect()
    };
    let mut lost = left(&of(old, Kind::Check), &of(new, Kind::Check));
    let tests = [of(old, Kind::Test), of(new, Kind::Test)];
    // What is left on both sides: a test that moved keeps its name, and one with a new name keeps
    // its body.
    let place = |own: &Proof<'a>| (own.path, own.test);
    let left_place = unpaired(&tests[0], &tests[1], place);
    let added = unpaired(&tests[1], &tests[0], place);
    let still_gone = unpaired(&left_place, &added, |own| own.test);
    let still_added = unpaired(&added, &left_place, |own| own.test);
    let gone = unpaired(&still_gone, &still_added, |own| own.body);
    let names: BTreeSet<_> = gone.iter().map(place).collect();
    let files: BTreeSet<_> = gone.iter().map(|own| own.path).collect();
    lost.retain(|own| {
        let is_with_file = own.has_no_file && files.contains(own.path);
        !is_with_file && !names.contains(&place(own))
    });
    lost.extend(gone);
    lost.extend(of(new, Kind::Skip));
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

/// Those of `from` without an equal in `to`, one for one. An equal in the same test comes first,
/// so a test that did not change loses nothing to another one.
fn left<'a>(from: &[Proof<'a>], to: &[Proof<'a>]) -> Vec<Proof<'a>> {
    let near = |own: &Proof<'a>| (own.path, own.test, own.key);
    let rest = unpaired(from, to, near);
    let mut others = unpaired(to, from, near);
    others.retain(|own| !own.is_off);
    unpaired(&rest, &others, |own| own.key)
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

/// The first new check of a test, and how many there are.
type NewChecks<'a> = (Proof<'a>, usize);

/// What stands in the tests now: the line of each, and the first check that is new in it,
/// with how many there are.
#[derive(Debug, Default)]
struct Now<'a> {
    lines: BTreeMap<(&'a Arc<Path>, NameId), u32>,
    checks: BTreeMap<(&'a Arc<Path>, NameId), NewChecks<'a>>,
}

impl<'a> Now<'a> {
    fn of(old: &[Proof<'a>], new: &[Proof<'a>]) -> Self {
        let mut now = Self::default();
        for own in new.iter().filter(|own| own.kind == Kind::Test) {
            now.lines.entry((own.path, own.test)).or_insert(own.line);
        }
        let added = unpaired(new, old, |own| (own.kind, own.path, own.test, own.key));
        for own in added.iter().filter(|own| own.kind == Kind::Check) {
            now.checks
                .entry((own.path, own.test))
                .or_insert((*own, 0))
                .1 += 1;
        }
        now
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
            match now.checks.get(&key) {
                Some((new, count)) if *count >= proofs.len() => {
                    format!("`{lost}` became `{}`{more}", shown(Some(new)))
                }
                Some((new, _)) => format!(
                    "it no longer has `{lost}`{more}, and fewer are new, such as `{}`",
                    shown(Some(new))
                ),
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
