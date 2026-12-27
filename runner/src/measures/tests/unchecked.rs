//! The row `tests-without-check`: a test that calls code and in which nothing can fail but a
//! crash.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use super::facts::{CALL, SKIP, Seen, SeenFile, files, has_functions};
use super::reader::Role;
use super::{Answers, MeasureId, View};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::{NameId, SideSet, SourceFile};
use crate::engine::{Family, Project};
use crate::measures::changed::is_changed;
use crate::measures::meaning::is_same_at;
use crate::measures::unread::{Hidden, Unread};

pub(super) const ROW: MeasureId = MeasureId("tests-without-check");

/// The open tests of one merge base.
#[derive(Debug, Default)]
struct Before<'a> {
    /// Those for which it is sure, with their files, and those that a check may stand behind.
    sure: BTreeSet<(NameId, &'a Path)>,
    unclear: BTreeSet<(NameId, &'a Path)>,
    /// The names of those whose file is gone. The test may stand elsewhere now.
    moved: BTreeSet<NameId>,
    moved_unclear: BTreeSet<NameId>,
    /// The position of the base.
    at: usize,
    /// The helpers that could fail there, by themselves or in one that they call, and cannot now or
    /// stand in another folder.
    lost: BTreeSet<&'a str>,
    /// What was not read there and is another text now. A test can stand in it.
    unread: Hidden<'a>,
}

impl<'a> Before<'a> {
    fn new(
        view: &View<'a>,
        (base, at): (&'a Project, usize),
        now: &Failing<'a>,
    ) -> Result<Self, Reason> {
        let all = files(view, base.records())?;
        let mut unread = Unread::of(view, (base, SideSet::base(at)), |_| true)?;
        let known = Failing::of(&all);
        let lost = known.near().filter(|own| !now.has(own));
        let mut before = Self {
            at,
            lost: lost.map(|(name, _)| base.name(*name)).collect(),
            ..Self::default()
        };
        for own in open_tests(view, (&all, &known), &unread)? {
            let is_moved = !own.file.side.has(SideSet::HEAD);
            let (places, names) = if own.doubt.is_some() {
                (&mut before.unclear, &mut before.moved_unclear)
            } else {
                (&mut before.sure, &mut before.moved)
            };
            places.insert((own.test.name, &own.file.path));
            if is_moved {
                names.insert(own.test.name);
            }
        }
        unread.retain(|own| is_changed(own.file));
        before.unread = Hidden::new(view, unread)?;
        Ok(before)
    }

    fn had(&self, own: &Open<'_>, name: &str) -> BaseMatch {
        let key = (own.test.name, &*own.file.path);
        if self.sure.contains(&key) || self.moved.contains(&key.0) {
            return BaseMatch::There;
        }
        let place = Place::lines(&own.file.path, LineRange::one(own.test.line));
        if self.unclear.contains(&key) || self.moved_unclear.contains(&key.0) {
            return BaseMatch::NotKnown(place.gap(Reason::PartUnread));
        }
        self.unread
            .naming(name)
            .map_or(BaseMatch::NotThere, |part| {
                BaseMatch::NotKnown(part.gap.clone())
            })
    }

    /// True when a test that was not read is as open as it was.
    fn keeps(&self, unread: &Unread<'_>) -> bool {
        if !unread.was_at(self.at) {
            return false;
        }
        self.lost.is_empty()
            || unread
                .words()
                .is_some_and(|mut words| !words.any(|word| self.lost.contains(word)))
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let head = files(view, view.head().records())?;
    out.looked(ROW, head.iter().map(|own| own.tests).sum());
    let unread = Unread::of(view, (view.head(), SideSet::HEAD), |_| true)?;
    let now = Failing::of(&head);
    // Without a base the view has noted why, so nothing is called new.
    let bases = view.bases().unwrap_or_default().iter().enumerate();
    let bases = bases.map(|(at, base)| Before::new(view, (base, at), &now));
    let bases: Vec<Before<'_>> = bases.collect::<Result<_, _>>()?;
    for own in open_tests(view, (&head, &now), &unread)? {
        let name = view.head().name(own.test.name);
        let place = Place::lines(&own.file.path, LineRange::one(own.test.line)).named(name);
        if let Some(gap) = own.doubt {
            let key = (own.test.name, &*own.file.path);
            // The check that nobody can see is no news in a file that is the same.
            let was = |base: &Before<'_>| {
                is_same_at(own.file, base.at)
                    && (base.sure.contains(&key) || base.unclear.contains(&key))
            };
            let is_old = bases.iter().any(was);
            for doubt in [place.gap(Reason::PartUnread), gap] {
                if is_old {
                    out.unknown_before(ROW, doubt);
                } else {
                    out.unknown(ROW, doubt);
                }
            }
            continue;
        }
        let text =
            "only a crash of what it calls can fail this test, as far as names and helpers show";
        let mut finding = Finding::new(place, text);
        finding.at_base = bases.iter().map(|base| base.had(&own, name)).collect();
        out.finding(ROW, finding);
    }
    for own in &unread {
        if !own.file.class.may_get_finding() {
            continue;
        }
        if bases.iter().any(|base| base.keeps(own)) {
            out.unknown_before(ROW, own.gap.clone());
        } else {
            out.unknown(ROW, own.gap.clone());
        }
    }
    if view.list_gaps().next().is_none() {
        out.weighed(ROW);
    }
    Ok(())
}

/// Functions of test code in which something can fail.
#[derive(Debug, Default)]
struct Helpers<'a> {
    all: BTreeSet<NameId>,
    /// The same with their folders. The name comes first: most comparisons end there, and one of
    /// paths takes long.
    near: BTreeSet<(NameId, Option<&'a Path>)>,
    /// Every name can be one.
    is_any: bool,
}

impl<'a> Helpers<'a> {
    /// The blocks of `own` that can be called and for which `can_fail` holds. A test can be
    /// called too, but not one of JavaScript: its name is a title.
    fn add(&mut self, own: &SeenFile<'a>, can_fail: impl Fn(&Seen<'a>) -> bool) {
        let has_functions = own.file.language.is_some_and(has_functions);
        let is_named = |block: &&Seen<'a>| match block.role {
            Role::Helper => true,
            Role::Test => has_functions,
            Role::Group => false,
        };
        let helpers = own.blocks.iter().filter(is_named);
        for block in helpers.filter(|block| can_fail(block)) {
            self.all.insert(block.name);
            self.near.insert((block.name, own.file.path.parent()));
        }
    }

    /// Adds each word of a text that was not read. When nobody knows the words, every name counts.
    fn add_words(&mut self, view: &View<'_>, part: &Unread<'a>) -> Result<(), Reason> {
        let folder = part.file.path.parent();
        let Some(words) = part.words() else {
            self.is_any = true;
            return Ok(());
        };
        for word in words {
            view.work().draw(1)?;
            if let Some(name) = view.head().find(word) {
                self.all.insert(name);
                self.near.insert((name, folder));
            }
        }
        Ok(())
    }

    /// True when `block`, which stands in the file `own`, calls one of them.
    fn are_called(&self, own: &SeenFile<'a>, block: &Seen<'a>) -> bool {
        let folder = own.file.path.parent();
        block.of(CALL).any(|note| {
            let is_far = note.value == 1;
            note.name.is_some_and(|name| {
                self.is_any
                    || self.near.contains(&(name, folder))
                    || (is_far && self.all.contains(&name))
            })
        })
    }
}

/// The functions of test code in which something can fail by itself.
fn checking<'a>(all: &[SeenFile<'a>]) -> Helpers<'a> {
    let mut checking = Helpers::default();
    for own in all {
        checking.add(own, |block| block.can_fail);
    }
    checking
}

/// Those that call one of `checking`.
fn calling<'a>(all: &[SeenFile<'a>], checking: &Helpers<'a>) -> Helpers<'a> {
    let mut calling = Helpers::default();
    for own in all {
        calling.add(own, |block| checking.are_called(own, block));
    }
    calling
}

/// The functions of the tests of one side in which something can fail.
pub(super) struct Failing<'a> {
    checking: Helpers<'a>,
    calling: Helpers<'a>,
}

impl<'a> Failing<'a> {
    pub(super) fn of(all: &[SeenFile<'a>]) -> Self {
        let checking = checking(all);
        Self {
            calling: calling(all, &checking),
            checking,
        }
    }

    /// The name of each one.
    pub(super) fn names(&self) -> impl Iterator<Item = NameId> {
        self.checking.all.iter().chain(&self.calling.all).copied()
    }

    /// The name and the folder of each one.
    fn near(&self) -> impl Iterator<Item = &(NameId, Option<&'a Path>)> {
        self.checking.near.iter().chain(&self.calling.near)
    }

    fn has(&self, own: &(NameId, Option<&'a Path>)) -> bool {
        self.checking.near.contains(own) || self.calling.near.contains(own)
    }
}

/// What one family of languages has in the text that was not read.
struct Doubtful<'g, 'a> {
    first: &'g Gap,
    hidden: Helpers<'a>,
    /// The helpers that call one of those.
    over: Helpers<'a>,
}

/// A test without a check.
struct Open<'a> {
    file: &'a SourceFile,
    test: Seen<'a>,
    /// What was not read and can hold a check for it.
    doubt: Option<Gap>,
}

/// The tests of one side without a check, also not in a function that they call or that this one
/// calls. Functions are known by their names alone, so a name that two of them share counts for
/// both, in one folder or where the file imports it. In what was not read each word can be such a
/// function.
fn open_tests<'a>(
    view: &View<'_>,
    (all, failing): (&[SeenFile<'a>], &Failing<'a>),
    unread: &[Unread<'a>],
) -> Result<Vec<Open<'a>>, Reason> {
    let blocks = || all.iter().map(|own| own.blocks.len() as u64).sum();
    view.work().draw(blocks())?;
    let mut found = Vec::new();
    let is_open = |own: &SeenFile<'a>, test: &Seen<'a>, by: [&Helpers<'a>; 2]| {
        !by.iter().any(|helpers| helpers.are_called(own, test))
    };
    for own in all.iter().filter(|own| own.file.class.may_get_finding()) {
        for (at, test) in own.blocks.iter().enumerate() {
            let is_bare =
                test.role == Role::Test && !test.can_fail && test.of(SKIP).next().is_none();
            if is_bare && is_open(own, test, [&failing.checking, &failing.calling]) {
                let next = own.blocks.get(at + 1).map(|next| next.line);
                found.push((own, *test, next));
            }
        }
    }
    let mut parts: HashMap<&Path, Vec<&Unread<'a>>> = HashMap::new();
    // A test calls only helpers of its own family of languages.
    let mut doubts: BTreeMap<Family, Doubtful<'_, 'a>> = BTreeMap::new();
    if !found.is_empty() {
        for part in unread {
            view.work().draw(1)?;
            parts.entry(&part.file.path).or_default().push(part);
            let Some(family) = part.file.language.map(Family::of) else {
                continue;
            };
            let doubt = doubts.entry(family).or_insert_with(|| Doubtful {
                first: &part.gap,
                hidden: Helpers::default(),
                over: Helpers::default(),
            });
            doubt.hidden.add_words(view, part)?;
        }
    }
    let family_of = |own: &SeenFile<'a>| own.file.language.map(Family::of);
    if !doubts.is_empty() {
        view.work().draw(blocks())?;
        for own in all {
            if let Some(doubt) = family_of(own).and_then(|family| doubts.get_mut(&family)) {
                let Doubtful { hidden, over, .. } = doubt;
                over.add(own, |block| hidden.are_called(own, block));
            }
        }
    }
    let open = found.into_iter().map(|(own, test, next)| {
        let mut parts = parts.get(&*own.file.path).into_iter().flatten();
        let inside = parts.find(|part| {
            part.gap.lines.is_none_or(|lines| {
                lines.last >= test.line && next.is_none_or(|next| lines.first <= next)
            })
        });
        let behind = family_of(own)
            .and_then(|family| doubts.get(&family))
            .filter(|doubt| !is_open(own, &test, [&doubt.hidden, &doubt.over]))
            .map(|doubt| doubt.first);
        Open {
            file: own.file,
            test,
            doubt: inside.map(|part| &part.gap).or(behind).cloned(),
        }
    });
    Ok(open.collect())
}
