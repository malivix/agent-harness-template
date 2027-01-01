//! The `BothSides` type, and the run that fills it: mutants of lines that the change left alone, tried
//! on the checkout and on the merge base.
//!
//! One that tests notice only now, or that other tests notice, shows what the change made these lines
//! mean.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::list::{List, Numbered, unchanged};
use super::run::{Work, turns};
use super::sandbox::Sandbox;
use super::shop::Shop;
use super::suite::Stop;
use super::trying::Tried;
use super::{Clock, MutantState, Place, Room, places};
use crate::engine::facts::SourceSet;

/// A mutant of a line that the change left alone, tried before and after the change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BothSides {
    /// The file, relative to the project, with `/`.
    pub path: String,
    /// The line after the change, from 1.
    pub line: u32,
    /// The function around it.
    pub function: String,
    /// The tests that failed with it after the change.
    #[serde(default)]
    pub noticed_by: Vec<String>,
    /// The tests that failed with it before the change.
    #[serde(default)]
    pub noticed_before: Vec<String>,
}

/// What stands for the tests when the program broke or did not end.
const NO_TEST: &str = "(the program did not end)";

/// Tries them. Empty when there is no change, no merge base, or no build of one side.
pub(super) fn run(set: &SourceSet, shop: &Shop<'_>, parent: &Path, clock: Clock) -> Vec<BothSides> {
    let Ok([base]) = set.change.bases.as_deref() else {
        return Vec::new();
    };
    let after = unchanged(set);
    let folder = shop.room.folder().join("base");
    if after.all.is_empty() {
        return Vec::new();
    }
    let Some(files) = check_out(&set.root, base, shop.room, &folder) else {
        return Vec::new();
    };
    let before = before(set, &folder, &after);
    let kept: BTreeSet<u32> = before.all.iter().map(|own| own.id).collect();
    let after = List {
        all: after
            .all
            .into_iter()
            .filter(|own| kept.contains(&own.id))
            .collect(),
        ..List::default()
    };
    let Ok(room) = Room::open(parent, &folder, clock.end()) else {
        return Vec::new();
    };
    let sandbox = Sandbox::new(room.folder());
    if sandbox.trial(&folder, &room.run(), &room.log()).is_err() {
        return Vec::new();
    }
    let old = Shop {
        room: &room,
        sandbox: &sandbox,
        checkout: &folder,
        tools: shop.tools,
        threads: shop.threads,
        is_full: std::cell::Cell::new(false),
    };
    let now = noticed(shop, &super::run::files_of(set), &after, clock.part(2));
    let then = noticed(&old, &files, &before, clock);
    let both = after.all.iter().filter_map(|own| {
        Some(BothSides {
            path: crate::walk::path_text(&own.path),
            line: own.place.line,
            function: own.place.function.clone(),
            noticed_by: now.get(&own.id)?.clone(),
            noticed_before: then.get(&own.id)?.clone(),
        })
    });
    both.collect()
}

/// The tests that noticed each mutant that was tried.
fn noticed(
    shop: &Shop<'_>,
    files: &BTreeSet<PathBuf>,
    found: &List,
    clock: Clock,
) -> BTreeMap<u32, Vec<String>> {
    let mut all = BTreeMap::new();
    let groups = turns(&found.all);
    let count = groups.len();
    for (at, (language, own)) in groups.into_iter().enumerate() {
        let work = Work {
            shop,
            files,
            found,
            stop: Stop::AtEnd,
            clock: clock.part(u32::try_from(count - at).unwrap_or(1)),
            compares: false,
        };
        if let Ok(tried) = work.language(language, &own) {
            all.extend(names(&tried));
        }
    }
    all
}

fn names(tried: &Tried) -> BTreeMap<u32, Vec<String>> {
    let mut all = BTreeMap::new();
    for (id, answer) in &tried.answers {
        // A line that no test runs has the same effect as the code as it is.
        if !answer.state.is_tried() && answer.state != MutantState::Unreached {
            continue;
        }
        let tests = answer.noticed_by.iter();
        let mut names: Vec<String> = tests.map(|test| tried.tests[*test].name.clone()).collect();
        if names.is_empty() && answer.state.is_noticed() {
            names.push(NO_TEST.to_owned());
        }
        names.sort_unstable();
        all.insert(*id, names);
    }
    all
}

/// The same mutants in the files of the merge base. One that is not there is left out.
fn before(set: &SourceSet, folder: &Path, after: &List) -> List {
    let mut out = List::default();
    let paths: BTreeSet<&PathBuf> = after.all.iter().map(|own| &own.path).collect();
    for path in paths {
        let changed = set.change.files.iter().find(|own| *own.path == **path);
        let old = changed
            .and_then(|own| own.old_path.as_deref())
            .unwrap_or(path);
        let of_file = after.all.iter().filter(|own| own.path == *path);
        let of_file: Vec<&Numbered> = of_file.collect();
        let Some(language) = of_file.first().map(|own| own.language) else {
            continue;
        };
        let (Ok(new_text), Ok(text)) = (
            std::fs::read(set.root.join(path)),
            std::fs::read(folder.join(old)),
        ) else {
            continue;
        };
        let find = |bytes: &[u8]| places::find(language, bytes, &|_| true).unwrap_or_default();
        let there = keyed(find(&text));
        let here = keyed(find(&new_text));
        for own in of_file {
            let is_own = |place: &&(Key, Place)| place.1 == own.place;
            let key = here.iter().find(is_own).map(|(key, _)| key);
            let same = key.and_then(|key| there.iter().find(|(other, _)| other == key));
            if let Some((_, place)) = same {
                out.all.push(Numbered {
                    id: own.id,
                    path: old.to_path_buf(),
                    language,
                    place: place.clone(),
                });
            }
        }
    }
    out
}

/// What makes a place the same one in both texts: its function, what it changes, and which of those
/// that look the same it is.
type Key = (String, String, String, usize);

fn keyed(places: Vec<Place>) -> Vec<(Key, Place)> {
    let mut seen: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    let keyed = places.into_iter().map(|place| {
        let name = (place.function.clone(), place.was.clone(), place.now.clone());
        let turn = seen.entry(name.clone()).or_default();
        *turn += 1;
        ((name.0, name.1, name.2, *turn), place)
    });
    keyed.collect()
}

/// Writes the files of the commit `base` into `folder` of `room`, and gives their names. The index of the
/// checkout stays as it is.
fn check_out(root: &Path, base: &str, room: &Room, folder: &Path) -> Option<BTreeSet<PathBuf>> {
    let index = folder.with_extension("index");
    room.forget(folder);
    room.forget(&index);
    room.folder_at(folder).ok()?;
    let git = |args: &[&str]| {
        let mut git = Command::new("git");
        git.arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_INDEX_FILE", &index);
        git
    };
    let is_read = crate::launch::status(&mut git(&["read-tree", base]))
        .ok()?
        .success();
    let mut prefix = std::ffi::OsString::from("--prefix=");
    prefix.push(folder);
    prefix.push("/");
    let mut write = git(&["checkout-index", "--all", "--quiet"]);
    let is_written = is_read && crate::launch::status(write.arg(prefix)).ok()?.success();
    let listed = crate::launch::output(&mut git(&["ls-files", "-z"])).ok()?;
    room.forget(&index);
    if !is_written || !listed.status.success() {
        return None;
    }
    let names = String::from_utf8(listed.stdout).ok()?;
    let names = names.split('\0').filter(|name| !name.is_empty());
    Some(names.map(PathBuf::from).collect())
}
