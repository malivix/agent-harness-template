//! Lists the places for mutants: on the changed lines, or a sample of the whole project.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{Clock, MutantKind, Place, ReportScope, places};
use crate::engine::answer::LineRange;
use crate::engine::facts::{PathClass, SideSet, SourceFile, SourceLanguage, SourceSet};

/// The most mutants of a change that are tried in a run with a limit.
const MOST: usize = 60;

/// How many places a sample has.
const SAMPLE: usize = 100;

/// How many places of unchanged lines are tried on both sides.
const UNCHANGED: usize = 30;

/// A place with its number and its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Numbered {
    /// From 1 on. The switch takes 0 for none.
    pub(super) id: u32,
    pub(super) path: PathBuf,
    pub(super) language: SourceLanguage,
    pub(super) place: Place,
}

/// What there is to try.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct List {
    pub(super) all: Vec<Numbered>,
    /// The product files with changed lines, by language. A language can be here without a place.
    pub(super) files: Vec<(SourceLanguage, PathBuf, Vec<LineRange>)>,
    /// The names of the tests that the change adds.
    pub(super) new_tests: BTreeSet<String>,
    /// The change only adds lines to the files with places.
    pub(super) is_all_new: bool,
    /// How many places are above the limit.
    pub(super) above: usize,
}

/// The places for `scope`. A change has no limit when `clock` has none.
pub(super) fn list(set: &SourceSet, scope: ReportScope, clock: Clock) -> List {
    let mut out = List {
        is_all_new: scope == ReportScope::Change,
        ..List::default()
    };
    let heads = set.files.iter().filter(|file| file.side.has(SideSet::HEAD));
    for file in heads.filter(|file| !file.look.is_link()) {
        let Some(language) = file.language else {
            continue;
        };
        let changed = set.change.files.iter().find(|own| own.path == file.path);
        let lines = changed.map_or(&[][..], |own| &own.added[..]);
        if scope == ReportScope::Change && lines.is_empty() {
            continue;
        }
        let Ok(text) = std::fs::read(set.root.join(&file.path)) else {
            continue;
        };
        if scope == ReportScope::Change {
            let is_new = |line: u32| is_in(lines, line);
            let names = places::tests_on(language, &text, &is_new).unwrap_or_default();
            out.new_tests.extend(names);
        }
        if !is_product(file) {
            continue;
        }
        let path = file.path.to_path_buf();
        out.is_all_new &= changed.is_some_and(|own| own.removed.is_empty());
        out.files.push((language, path.clone(), lines.to_vec()));
        let is_wanted = |line: u32| scope == ReportScope::Sample || is_in(lines, line);
        let found = places::find(language, &text, &is_wanted).unwrap_or_default();
        out.all.extend(found.into_iter().map(|place| Numbered {
            id: 0,
            path: path.clone(),
            language,
            place,
        }));
    }
    let most = match scope {
        ReportScope::Sample => SAMPLE,
        ReportScope::Change if clock.is_open() => usize::MAX,
        ReportScope::Change => MOST,
    };
    choose(&mut out, scope, most);
    out
}

/// Places on lines that the change left alone, in files that it changed.
pub(super) fn unchanged(set: &SourceSet) -> List {
    let mut out = List::default();
    for changed in set.change.files.iter().filter(|own| !own.added.is_empty()) {
        let mut files = set.files.iter().filter(|file| file.side.has(SideSet::HEAD));
        let file = files.find(|file| file.path == changed.path && !file.look.is_link());
        let Some((file, language)) = file.and_then(|file| Some((file, file.language?))) else {
            continue;
        };
        if !is_product(file) {
            continue;
        }
        let Ok(text) = std::fs::read(set.root.join(&file.path)) else {
            continue;
        };
        let is_wanted = |line: u32| !is_in(&changed.added, line);
        let found = places::find(language, &text, &is_wanted).unwrap_or_default();
        out.all.extend(found.into_iter().map(|place| Numbered {
            id: 0,
            path: file.path.to_path_buf(),
            language,
            place,
        }));
    }
    choose(&mut out, ReportScope::Sample, UNCHANGED);
    out
}

fn is_in(lines: &[LineRange], line: u32) -> bool {
    lines.iter().any(|own| own.touches(LineRange::one(line)))
}

/// Code of the product that a person wrote. A stub of types has no code.
fn is_product(file: &SourceFile) -> bool {
    let is_stub = file.path.extension().is_some_and(|ending| ending == "pyi");
    file.class == PathClass::Product && !file.hidden && !file.is_go_test() && !is_stub
}

/// Leaves out what is above the limit, and numbers the rest by path and line.
fn choose(out: &mut List, scope: ReportScope, most: usize) {
    let before = out.all.len();
    match scope {
        // The same places as long as their lines stay, and spread over all files.
        ReportScope::Sample => {
            out.all.retain(|own| own.place.edit.is_ok());
            out.all
                .sort_by_cached_key(|own| mark(&own.path, &own.place));
            out.all.truncate(most);
        }
        ReportScope::Change => {
            // One that cannot be tried takes the place of no other.
            out.all
                .sort_by_key(|own| (own.place.edit.is_err(), own.place.kind));
            let can = out.all.partition_point(|own| own.place.edit.is_ok());
            let rest = out.all.split_off(can);
            out.all.truncate(most);
            out.all.extend(rest);
            out.above = before - out.all.len();
        }
    }
    out.all.sort_by(|one, two| {
        let key = |own: &Numbered| (own.path.clone(), own.place.line, own.place.kind);
        key(one).cmp(&key(two))
    });
    for (id, own) in (1..).zip(&mut out.all) {
        own.id = id;
    }
}

/// A number that says nothing about the place.
fn mark(path: &Path, place: &Place) -> String {
    let kind = match place.kind {
        MutantKind::Emptied => &place.now,
        MutantKind::LeftOutCall
        | MutantKind::TurnedCondition
        | MutantKind::AndOr
        | MutantKind::Edge => &place.was,
    };
    let text = format!("{}\0{}\0{kind}", path.display(), place.function);
    crate::sha256::hex(text.as_bytes())
}
