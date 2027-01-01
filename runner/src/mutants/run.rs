//! Tries the mutants of a project, one language after the other, and writes what came of them.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZero;
use std::path::{Path, PathBuf};

use super::go::Go;
use super::list::{List, Numbered, list};
use super::place::Edit;
use super::python::Python;
use super::quiet::quiet;
use super::sandbox::Sandbox;
use super::schema::{self, Written};
use super::shop::Shop;
use super::suite::{Built, Stop, Suite};
use super::trying::{self, Plan, Tried};
use super::{
    Clock, Mutant, MutantReport, MutantState, Refusal, ReportScope, Room, both_sides, equal, room,
    rust, strays, stryker,
};
use crate::engine::answer::Reason;
use crate::engine::facts::{SideSet, SourceLanguage, SourceSet};

/// More builds than this do not help: the text is then not what the compiler thinks it is.
const BUILDS: usize = 3;

/// What to try.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    /// The files of the project and what the change is.
    pub sources: &'a SourceSet,
    /// Which lines.
    pub scope: ReportScope,
    /// How long it may take.
    pub clock: Clock,
    /// Where the rooms are. `None` for the cache folder of the user.
    pub rooms: Option<&'a Path>,
}

/// Tries the mutants.
///
/// # Errors
///
/// When nothing can be tried: without a merge base, a sandbox or a build.
pub fn run(ask: &Ask<'_>) -> Result<MutantReport, Refusal> {
    let set = ask.sources;
    if let (ReportScope::Change, Err(reason)) = (ask.scope, &set.change.bases) {
        // The run knows why there is none, and says it.
        let help = if *reason == Reason::NoMergeBase {
            ""
        } else {
            "fetch the default branch with its history: `git fetch --unshallow origin`"
        };
        return Err(Refusal::new(reason.text(), help));
    }
    let found = list(set, ask.scope, ask.clock);
    let tree = set.change.head.as_deref();
    let tree = tree
        .and_then(|head| tree_of(&set.root, head))
        .unwrap_or_default();
    let mut report = MutantReport::new(tree, ask.scope);
    if found.above > 0 {
        report.above_limit = u32::try_from(found.above).unwrap_or(u32::MAX);
    }
    if found.all.iter().all(|own| own.place.edit.is_err()) {
        report.mutants = found.all.iter().map(open_mutant).collect();
        return Ok(report);
    }
    let parent = ask.rooms.map(Path::to_path_buf);
    let parent = parent
        .or_else(room::parent_of_rooms)
        .ok_or_else(|| Refusal::new("the user has no cache folder", "set `XDG_CACHE_HOME`"))?;
    let checkout = crate::real_path::canonical(&set.root);
    let room = Room::open(&parent, &checkout, ask.clock.end())?;
    let sandbox = Sandbox::new(room.folder());
    sandbox.trial(&checkout, &room.run(), &room.log())?;
    let shop = Shop {
        room: &room,
        sandbox: &sandbox,
        checkout: &checkout,
        tools: &checkout,
        threads: std::thread::available_parallelism().map_or(2, NonZero::get),
        is_full: Cell::new(false),
    };
    report.is_all_new = found.is_all_new;
    let done = each(ask, &shop, &found, &mut report);
    room.keep_small();
    done?;
    report.mutants.sort_by_key(|own| own.id);
    if ask.scope == ReportScope::Sample {
        report.both_sides = both_sides::run(set, &shop, &parent, ask.clock);
        room.keep_small();
    }
    Ok(report)
}

/// Tries the mutants of each language and adds the answers to `report`.
///
/// # Errors
///
/// When the disk is full, or when no language could be tried.
fn each(
    ask: &Ask<'_>,
    shop: &Shop<'_>,
    found: &List,
    report: &mut MutantReport,
) -> Result<(), Refusal> {
    let groups = turns(&found.all);
    let files = files_of(ask.sources);
    let mut refusals = Vec::new();
    let count = groups.len();
    for (at, (language, own)) in groups.into_iter().enumerate() {
        let clock = ask.clock.part(u32::try_from(count - at).unwrap_or(1));
        let work = Work {
            shop,
            files: &files,
            found,
            stop: match ask.scope {
                ReportScope::Change => Stop::AtFirst,
                ReportScope::Sample => Stop::AtEnd,
            },
            clock,
            compares: ask.scope == ReportScope::Sample || ask.clock.is_open(),
        };
        let tried = work.language(language, &own);
        if shop.is_full.get() {
            // What failed for want of room says nothing about a mutant.
            return Err(room::full());
        }
        match tried {
            Ok(tried) => add(report, &own, &tried, &found.new_tests),
            Err(refusal) => {
                report
                    .left_out
                    .push((language.name().to_owned(), refusal.why.clone()));
                report
                    .mutants
                    .extend(own.iter().map(|own| open_mutant(own)));
                refusals.push(refusal);
            }
        }
    }
    match refusals.pop() {
        Some(of_most) if refusals.len() + 1 == count => Err(of_most),
        _ => Ok(()),
    }
}

/// The places of each language, the most last: what the others leave of their time is for them.
pub(super) fn turns(all: &[Numbered]) -> Vec<(Language, Vec<&Numbered>)> {
    let mut turns: Vec<_> = Language::groups(all).into_iter().collect();
    turns.sort_by_key(|(_, own)| own.len());
    turns
}

/// The languages that differ in how tests run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Language {
    Rust,
    Python,
    Go,
    TypeScript,
}

impl Language {
    fn of(language: SourceLanguage) -> Self {
        match language {
            SourceLanguage::Rust => Self::Rust,
            SourceLanguage::Python => Self::Python,
            SourceLanguage::Go => Self::Go,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                Self::TypeScript
            }
        }
    }

    /// The places of each language.
    fn groups(all: &[Numbered]) -> BTreeMap<Self, Vec<&Numbered>> {
        let mut groups: BTreeMap<Self, Vec<&Numbered>> = BTreeMap::new();
        for own in all {
            groups.entry(Self::of(own.language)).or_default().push(own);
        }
        groups
    }

    /// The endings of its files.
    fn endings(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &["rs"],
            Self::Python => &["py", "pyi"],
            Self::Go => &["go"],
            Self::TypeScript => stryker::ENDINGS,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::TypeScript => "TypeScript",
        }
    }
}

/// The tree of a commit.
fn tree_of(root: &Path, commit: &str) -> Option<String> {
    let mut git = std::process::Command::new("git");
    git.arg("-C").arg(root);
    git.args(["rev-parse", "--verify", "--quiet"])
        .arg(format!("{commit}^{{tree}}"));
    let output = crate::launch::output(&mut git).ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}

/// All that the work on one language needs.
pub(super) struct Work<'a> {
    pub(super) shop: &'a Shop<'a>,
    /// The files of the checkout.
    pub(super) files: &'a BTreeSet<PathBuf>,
    pub(super) found: &'a List,
    pub(super) stop: Stop,
    pub(super) clock: Clock,
    /// Whether the compiler is asked about the survivors.
    pub(super) compares: bool,
}

/// The files that are there now.
pub(super) fn files_of(set: &SourceSet) -> BTreeSet<PathBuf> {
    let heads = set.files.iter();
    let heads = heads.filter(|file| file.side.has(SideSet::HEAD));
    heads.map(|file| file.path.to_path_buf()).collect()
}

impl Work<'_> {
    fn suite(&self, language: Language) -> Result<Box<dyn Suite + '_>, Refusal> {
        let own = self.found.all.iter();
        let own = own.filter(|own| Language::of(own.language) == language);
        let files: BTreeSet<PathBuf> = own.map(|own| own.path.clone()).collect();
        let files: Vec<PathBuf> = files.into_iter().collect();
        match language {
            Language::Rust => Ok(Box::new(rust::Rust::new(self.shop, &files, self.files)?)),
            Language::Python => Ok(Box::new(Python::new(self.shop, &files, self.files))),
            Language::Go => Ok(Box::new(Go::new(self.shop, &files, self.files)?)),
            Language::TypeScript => Err(Refusal::new("Stryker has a switch of its own", "")),
        }
    }

    pub(super) fn language(
        &self,
        language: Language,
        places: &[&Numbered],
    ) -> Result<Tried, Refusal> {
        if language == Language::TypeScript {
            let how = (self.stop, self.clock.end());
            return stryker::run(self.shop, self.files, places, how);
        }
        let mut suite = self.suite(language)?;
        let built = self.build(&mut *suite, places)?;
        let mut order: Vec<&&Numbered> = places
            .iter()
            .filter(|own| built.contains(&own.id))
            .collect();
        order.sort_by_key(|own| (own.place.kind, own.id));
        let order: Vec<u32> = order.iter().map(|own| own.id).collect();
        let note = format!("times-{}.json", language.name());
        let old = self.shop.room.note(&note);
        let old: BTreeMap<String, f64> = old
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let marks = suite.marks(places);
        let endings = language.endings();
        let unasked = strays::strays(self.shop.checkout, self.files, endings, &suite.names());
        let plan = Plan {
            mutants: &order,
            new_tests: &self.found.new_tests,
            stop: self.stop,
            clock: self.clock,
            seconds: &old,
            marks: &marks,
            unasked: &unasked,
            threads: self.shop.threads,
        };
        let mut tried = trying::run(&mut *suite, &plan)?;
        let mut times = old;
        times.extend(tried.seconds.clone());
        if let Ok(text) = serde_json::to_string(&times) {
            self.shop.room.keep_note(&note, &text);
        }
        if self.compares {
            self.compare(&*suite, places, &mut tried)?;
        }
        Ok(tried)
    }

    /// Takes the survivors out that the compiler makes the same program from.
    fn compare(
        &self,
        suite: &dyn Suite,
        places: &[&Numbered],
        tried: &mut Tried,
    ) -> Result<(), Refusal> {
        let survived = |own: &&&Numbered| {
            let answer = tried.answers.get(&own.id);
            answer.is_some_and(|answer| answer.state == MutantState::Survived)
        };
        let survivors: Vec<&Numbered> = places.iter().filter(survived).copied().collect();
        if !survivors.is_empty() {
            let root = self.shop.checkout;
            self.shop.room.copy(root, self.files, &BTreeMap::new())?;
        }
        let (equal, count) = equal::find(suite, self.shop, &survivors, self.clock.end());
        tried.compared = Some(count);
        for id in equal {
            if let Some(answer) = tried.answers.get_mut(&id) {
                answer.state = MutantState::Equal;
            }
        }
        Ok(())
    }

    /// Builds the tests with as many mutants as the compiler takes, and gives their numbers.
    fn build(&self, suite: &mut dyn Suite, places: &[&Numbered]) -> Result<BTreeSet<u32>, Refusal> {
        let root = self.shop.checkout;
        let mut kept: BTreeMap<u32, (&Numbered, &Edit)> = BTreeMap::new();
        for own in places {
            if let Ok(edit) = &own.place.edit {
                kept.insert(own.id, (own, edit));
            }
        }
        for _ in 0..BUILDS {
            let mut texts = BTreeMap::new();
            let mut written: BTreeMap<PathBuf, Written> = BTreeMap::new();
            let paths: BTreeSet<&PathBuf> = kept.values().map(|(own, _)| &own.path).collect();
            for path in paths {
                let text = std::fs::read_to_string(root.join(path)).map_err(|_error| {
                    Refusal::new(
                        format!("{} changed during the run", path.display()),
                        "run it again",
                    )
                })?;
                let here = kept.iter().filter(|(_, (own, _))| own.path == *path);
                let here: Vec<(u32, &Edit)> = here.map(|(id, (_, edit))| (*id, *edit)).collect();
                let language = kept.values().find(|(own, _)| own.path == *path);
                let language = language.map_or(SourceLanguage::Rust, |(own, _)| own.language);
                let new = schema::write(language, &text, &here);
                texts.insert(path.clone(), new.text.clone());
                written.insert(path.clone(), new);
            }
            for id in written.values().flat_map(|own| &own.refused) {
                kept.remove(id);
            }
            suite.add_switch(&mut texts)?;
            self.shop.room.copy(root, self.files, &texts)?;
            let refused = match suite.build(self.clock.end())? {
                Built::Ready => return Ok(kept.into_keys().collect()),
                Built::Refused(bytes) => bytes,
            };
            let ids = refused
                .iter()
                .filter_map(|(path, byte)| written.get(path)?.mutant_at(*byte));
            let ids: BTreeSet<u32> = ids.collect();
            if ids.is_empty() {
                return Err(Refusal::new(
                    "the tests do not build",
                    "make the tests of the project build first",
                ));
            }
            kept.retain(|id, _| !ids.contains(id));
        }
        Err(Refusal::new(
            format!("the changed code did not build after {BUILDS} tries"),
            "make the tests of the project build first",
        ))
    }
}

fn open_mutant(own: &Numbered) -> Mutant {
    Mutant {
        id: own.id,
        path: crate::walk::path_text(&own.path),
        line: own.place.line,
        kind: own.place.kind,
        function: own.place.function.clone(),
        was: own.place.was.clone(),
        now: own.place.now.clone(),
        advice: own.place.advice.clone(),
        state: MutantState::NotTried,
        reached_by: Vec::new(),
        noticed_by: Vec::new(),
        new_tests_only: false,
        why: own.place.edit.as_ref().err().map(|why| (*why).to_owned()),
        infected: None,
    }
}

/// Puts what was tried in one language into the report.
fn add(
    report: &mut MutantReport,
    places: &[&Numbered],
    tried: &Tried,
    new_tests: &BTreeSet<String>,
) {
    let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
    report.tests_asked += count(tried.asked);
    report.tests_all += count(tried.tests.len() - tried.ignored);
    report.tests_left_out |= tried.is_part;
    let quiet = |all: &[String]| all.iter().map(|own| quiet(own)).collect::<Vec<_>>();
    report.tests_unloaded.extend(quiet(&tried.unloaded));
    report.tests_unasked.extend(quiet(&tried.unasked));
    report.tests_skipped.extend(tried.skipped.iter().cloned());
    if let Some(compared) = tried.compared {
        *report.compared.get_or_insert(0) += count(compared);
    }
    report.tests_failing.extend(tried.failing.iter().cloned());
    let names = |tests: &[usize]| -> Vec<String> {
        let mut seen = BTreeSet::new();
        let all = tests.iter().map(|test| &tried.tests[*test].name);
        // A test that also ran with all features is one test.
        all.filter(|name| seen.insert(*name)).cloned().collect()
    };
    for own in places {
        let mut mutant = open_mutant(own);
        match tried.answers.get(&own.id) {
            Some(answer) => {
                mutant.state = answer.state;
                mutant.reached_by = names(&answer.reached_by);
                mutant.noticed_by = names(&answer.noticed_by);
                mutant.why = answer.why.map(str::to_owned);
                mutant.infected = answer.infected.map(count);
                let is_new = |name: &String| trying::is_new(name, new_tests);
                // An old test that ran it without its name was perhaps not asked.
                mutant.new_tests_only = !answer.is_outside
                    && !mutant.noticed_by.is_empty()
                    && mutant.noticed_by.iter().all(is_new);
            }
            None if mutant.why.is_none() => {
                mutant.why = Some("the compiler does not take it".to_owned());
            }
            None => {}
        }
        report.mutants.push(mutant);
    }
}

#[cfg(test)]
mod tests;
