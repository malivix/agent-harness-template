//! The adapter `overlay`: runs the tests of one side of a change on the code of the other side.
//!
//! - `fix-red-green`: the new tests must fail on the old code. Else nothing shows that they check
//!   the fix.
//! - `old-tests-respected`: the old tests must pass on the new code. Else old behavior changed.
//!
//! Each state is run twice, and only a test that says the same twice counts. A tree that does not
//! build says nothing: neither red nor green.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room, project_root};
use crate::engine::answer::Reason;
use crate::engine::facts::{FactGroup, FactSet, PathClass, SourceLanguage, SourceSet};
use crate::engine::{CommitKind, HistoryScope, Limits, Work, history};
use crate::exit::HarnessError;
use crate::store::{Store, StoreMode};

pub(crate) mod guarded;
mod made;
mod suite;
mod tree;

use suite::{Place, Results, Said};
use tree::{Side, Tree};

/// The adapter.
pub(super) const ADAPTER: Overlay = Overlay;

/// The only item of each row.
const ITEM: &str = "change";

const FIX: &str = "fix-red-green";
const OLD: &str = "old-tests-respected";

/// The adapter that swaps the tests of the sides.
#[derive(Clone, Copy, Debug)]
pub(super) struct Overlay;

/// What a row has to say, or why it has nothing to say.
type Answer = Result<Verdict, Reason>;

/// What was found.
#[derive(Debug, Default)]
struct Verdict {
    /// A finding in words.
    found: Option<String>,
    /// Some test could say more.
    is_open: bool,
}

impl Verdict {
    /// Nothing was found and nothing is in doubt.
    const CLEAR: Self = Self {
        found: None,
        is_open: false,
    };
}

impl Adapter for Overlay {
    fn name(&self) -> &'static str {
        "overlay"
    }

    fn run(&self, request: &Request, room: &Room) -> Result<Evidence, HarnessError> {
        // The step is killed at its deadline, and then nobody hears what is known by then.
        let limit = Duration::from_secs(request.deadline_s);
        let until =
            Instant::now() + limit.saturating_sub((limit / 10).min(Duration::from_secs(30)));
        let mut evidence = Evidence::begin(request, "tests", env!("CARGO_PKG_VERSION"));
        let folder = Path::new(&request.folder);
        let languages = languages_of(request);
        for probe in &request.probes {
            let made = judge_made(
                &folder.join(&probe.folder),
                &languages,
                &probe.row,
                room,
                until,
            );
            if let Ok(found) = made {
                let facts = found
                    .found
                    .into_iter()
                    .map(|text| fact(&probe.row, &probe.id, text));
                evidence
                    .probe_facts
                    .insert(probe.id.clone(), facts.collect());
            }
        }
        let is_made = folder.join("head").is_dir() && project_root(request) == folder;
        let mut change = None;
        for row in &request.rows {
            evidence
                .more_items
                .insert(row.clone(), vec![ITEM.to_owned()]);
            let answer = if is_made {
                judge_made(folder, &languages, row, room, until)
            } else {
                let change = change.get_or_insert_with(|| Judge::of_project(request, room, until));
                match change {
                    Ok(judge) => judge.answer(row),
                    Err(reason) => Err(*reason),
                }
            };
            match answer {
                Ok(Verdict { found, is_open }) => {
                    evidence
                        .facts
                        .extend(found.map(|text| fact(row, ITEM, text)));
                    if is_open {
                        let left = LeftOut::new(row, ITEM, Reason::PartUnread);
                        evidence.left_out.push(left);
                    } else {
                        evidence.done.insert(row.clone(), vec![ITEM.to_owned()]);
                    }
                }
                Err(reason) => evidence.left_out.push(LeftOut::new(row, ITEM, reason)),
            }
        }
        Ok(evidence)
    }
}

fn fact(row: &str, item: &str, text: String) -> EvidenceFact {
    EvidenceFact {
        row: row.to_owned(),
        item: item.to_owned(),
        path: None,
        line: None,
        value: 1.0,
        base: None,
        unit: None,
        tries: None,
        name: None,
        text: Some(text),
    }
}

/// The languages of the change first: their tools are surely needed.
fn languages_of(request: &Request) -> Vec<SourceLanguage> {
    let changed = request.changed.iter();
    let changed: Vec<_> = changed
        .filter_map(|file| SourceLanguage::of(Path::new(&file.path)))
        .collect();
    let mut languages = suite::LANGUAGES.to_vec();
    languages.sort_by_key(|language| !changed.contains(language));
    languages
}

/// A made project stands for a fix.
fn judge_made(
    folder: &Path,
    languages: &[SourceLanguage],
    row: &str,
    room: &Room,
    until: Instant,
) -> Answer {
    let language = languages.first().ok_or(Reason::ToolAbsent)?;
    let own = Room::open(room.folder()).map_err(|_error| Reason::ToolFailed)?;
    let set = made::change(folder, *language, &own)?;
    Judge::new(set, own, until)?.answer(row)
}

/// Runs the tests of one change.
#[derive(Debug)]
struct Judge {
    set: SourceSet,
    /// A commit of the change calls itself a fix. A made project stands for one.
    is_fix: bool,
    tree: Tree,
    until: Instant,
    room: Room,
}

impl Judge {
    fn of_project(request: &Request, room: &Room, until: Instant) -> Result<Self, Reason> {
        let base = match request.bases.as_slice() {
            [] => return Err(Reason::NoMergeBase),
            [base] => base,
            // The tests of one state cannot stand for those of another.
            _ => return Err(Reason::TooManyBases),
        };
        let set = crate::engine::sources(project_root(request), Some(base), &Limits::report(until));
        let set = set.map_err(|_error| Reason::Unreadable)?;
        if set.change.bases.as_deref() != Ok(std::slice::from_ref(base)) {
            return Err(Reason::OtherTree);
        }
        let work = Work::new(u64::MAX, Some(until), FactSet::of(&[FactGroup::History]));
        let store = Store::open(Path::new(""), StoreMode::Off);
        let commits = history(&set, HistoryScope::ThisChange, &store, &work)?.commits;
        let is_fix = commits.iter().any(|commit| commit.kind == CommitKind::Fix);
        let room = Room::open(room.folder()).map_err(|_error| Reason::ToolFailed)?;
        Ok(Self {
            is_fix,
            ..Self::new(set, room, until)?
        })
    }

    fn new(set: SourceSet, room: Room, until: Instant) -> Result<Self, Reason> {
        let tree = Tree::new(&set, room.folder())?;
        Ok(Self {
            set,
            is_fix: true,
            tree,
            until,
            room,
        })
    }

    fn answer(&mut self, row: &str) -> Answer {
        // Without another code no test can tell the sides apart. A query or a setting is code too.
        let is_code =
            |file: &tree::Differing| !file.is_test && file.class != Some(PathClass::Document);
        if !self.tree.files.iter().any(is_code) {
            return Ok(Verdict::CLEAR);
        }
        match row {
            FIX => self.fix(),
            OLD => self.old(),
            _ => Err(Reason::NotBuilt),
        }
    }

    /// Does a new test fail without the fix?
    fn fix(&mut self) -> Answer {
        use PathClass::{Document, Setting};
        if !self.is_fix {
            return Ok(Verdict::CLEAR);
        }
        let files = self.tests(Side::Head)?;
        if files.is_empty() {
            let is_quiet = |file: &tree::Differing| matches!(file.class, Some(Document | Setting));
            if self.tree.files.iter().all(is_quiet) {
                return Ok(Verdict::CLEAR);
            }
            // The row `fix-without-test` says so.
            return Err(Reason::Undefined);
        }
        let before = self.run(Side::Base, Side::Head, &files)?;
        let after = self.run(Side::Head, Side::Head, &files)?;
        let is_proof = |(name, said): (&String, &Said)| {
            *said == Said::Red && after.get(name) == Some(&Said::Green)
        };
        if before.iter().any(is_proof) {
            return Ok(Verdict::CLEAR);
        }
        // A test that was skipped, that calls something new, that nobody can part from the code or
        // that is not steady could still prove it.
        let is_green = |results: &Results| results.values().all(|said| *said == Said::Green);
        if self.tree.is_mixed || before != after || !is_green(&after) {
            return Err(Reason::PartUnread);
        }
        let count = before.len();
        let text =
            format!("every test in the changed test files also passes without the fix ({count})");
        Ok(Verdict {
            found: Some(text),
            is_open: false,
        })
    }

    /// Do the old tests that the change edits or deletes pass on its code?
    fn old(&mut self) -> Answer {
        let files = self.tests(Side::Base)?;
        if files.is_empty() {
            return Ok(Verdict {
                found: None,
                is_open: self.tree.is_mixed,
            });
        }
        let before = self.run(Side::Base, Side::Base, &files)?;
        let after = self.run(Side::Head, Side::Base, &files)?;
        let mut broken = Vec::new();
        // An old test that does not pass on its own code says nothing about the new one.
        let mut is_open = self.tree.is_mixed || before.values().any(|said| *said != Said::Green);
        for (name, _) in before.iter().filter(|(_, said)| **said == Said::Green) {
            match after.get(name) {
                Some(Said::Green) => {}
                Some(Said::Red) => broken.push(name.as_str()),
                Some(Said::Open) | None => is_open = true,
            }
        }
        if broken.is_empty() {
            return Ok(Verdict {
                found: None,
                is_open,
            });
        }
        let more = broken.len().saturating_sub(NAMES);
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        let count = broken.len();
        broken.truncate(NAMES);
        let text = format!(
            "old tests that this change edits or deletes fail on its code ({count}): {}{more}",
            broken.join(", ")
        );
        Ok(Verdict {
            found: Some(text),
            is_open,
        })
    }

    /// The test files of one side that differ.
    fn tests(&self, side: Side) -> Result<BTreeSet<PathBuf>, Reason> {
        let files = self.tree.files.iter();
        let files = files.filter(|file| file.tests_at.contains(&side));
        let mut tests = BTreeSet::new();
        for file in files {
            match SourceLanguage::of(&file.path) {
                Some(own) if suite::LANGUAGES.contains(&own) => {
                    tests.insert(file.path.clone());
                }
                // Their tests can say something else.
                Some(_) => return Err(Reason::ToolAbsent),
                // Data for tests, which `Tree` has seen.
                None => {}
            }
        }
        Ok(tests)
    }

    /// What the tests say twice.
    fn run(
        &mut self,
        code: Side,
        tests: Side,
        files: &BTreeSet<PathBuf>,
    ) -> Result<Results, Reason> {
        self.tree.switch(code, tests)?;
        let changed = self.tree.files.iter().filter(|file| !file.is_test);
        let changed: Vec<&Path> = changed.map(|file| &*file.path).collect();
        let place = Place {
            code: &changed,
            tree: &self.tree.folder,
            root: &self.set.root,
            room: self.room.folder(),
            until: self.until,
        };
        let first = suite::run(&place, files)?;
        let second = suite::run(&place, files)?;
        let mut steady = first;
        for (name, said) in &mut steady {
            if second.get(name) != Some(said) {
                *said = Said::Open;
            }
        }
        Ok(steady)
    }
}

/// The most tests that a finding names.
const NAMES: usize = 10;

#[cfg(test)]
mod tests;
