//! Who knows which code. An author is a number of eight bytes here, and nothing prints it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{ChangeStatus, ObjectId, PathClass, SideSet};
use crate::engine::{CommitFacts, History};
use crate::measures::{Answers, MeasureId, View};

pub(super) const EXPERIENCE: MeasureId = MeasureId("author-experience");
pub(super) const OWNERS: MeasureId = MeasureId("ownership-minor-authors");
pub(super) const TRUCK: MeasureId = MeasureId("truck-factor");

type Author = [u8; 8];

/// What an author with fewer commits of a file than this share is called in the literature: minor.
const MINOR_PERCENT: u64 = 5;

/// The commits of 12 months, when they tell people apart. A log that is cut counts too few commits
/// for everybody before the cut.
fn year<'a>(view: &View<'a>) -> Result<&'a History, Reason> {
    let year = view.year()?;
    if !year.has_lines() {
        return Err(Reason::PartialClone);
    }
    year.is_whole()?;
    let authors: BTreeSet<Author> = year.commits.iter().map(|commit| commit.author).collect();
    if authors.len() < 2 {
        return Err(Reason::OneAuthor);
    }
    Ok(year)
}

/// For each top folder that the change touches: how many commits its author made there before. With
/// several authors it is the one with the fewest.
pub(super) fn experience(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let change = view.change()?;
    change.bases.as_ref().map_err(|reason| *reason)?;
    let year = year(view)?;
    let own: HashSet<ObjectId> = change
        .commits
        .iter()
        .filter_map(|commit| ObjectId::parse(&commit.sha))
        .collect();
    let (now, before): (Vec<&CommitFacts>, Vec<_>) = year
        .commits
        .iter()
        .partition(|commit| own.contains(&commit.id));
    let mut made: HashMap<(Author, &Path), u64> = HashMap::new();
    for commit in before {
        for folder in folders(commit) {
            *made.entry((commit.author, folder)).or_default() += 1;
        }
    }
    out.looked(EXPERIENCE, own.len() as u64);
    let mut fewest: BTreeMap<&Path, u64> = BTreeMap::new();
    for commit in now {
        for folder in folders(commit) {
            let count = made.get(&(commit.author, folder)).copied().unwrap_or(0);
            let least = fewest.entry(folder).or_insert(count);
            *least = count.min(*least);
        }
    }
    for (folder, count) in fewest {
        let place = Place::project().named(&crate::walk::path_text(folder));
        out.value(
            EXPERIENCE,
            place,
            Sides::head(Value::count(count)),
            Rests::OnPlace,
        );
    }
    Ok(())
}

/// The top folders of the files of a commit. A file at the root stands in `.`.
fn folders(commit: &CommitFacts) -> BTreeSet<&Path> {
    let files = commit.files.iter();
    let top = files.map(|file| {
        let mut parts = file.path.iter();
        match (parts.next(), parts.next()) {
            (Some(first), Some(_)) => Path::new(first),
            _ => Path::new("."),
        }
    });
    top.collect()
}

/// What the commits of 12 months say about one file.
#[derive(Debug, Default)]
struct Known {
    /// Who made it, when that was in the year.
    maker: Option<Author>,
    commits: BTreeMap<Author, u64>,
}

/// The product files of today that a commit of the year touched, each with its authors. A file keeps
/// them when it moves.
fn files<'a>(view: &View<'a>, year: &'a History) -> BTreeMap<Arc<Path>, Known> {
    let sources = view.sources().files.iter();
    let here =
        sources.filter(|file| file.side.has(SideSet::HEAD) && file.class == PathClass::Product);
    let here: HashMap<&Path, &Arc<Path>> = here.map(|file| (&*file.path, &file.path)).collect();
    // The newest first: what a path of an older commit is called today.
    let mut today: HashMap<&'a Path, &'a Path> = HashMap::new();
    let mut found: BTreeMap<Arc<Path>, Known> = BTreeMap::new();
    for commit in &year.commits {
        for file in &commit.files {
            let path = file.path.as_path();
            let name = today.get(path).copied().unwrap_or(path);
            if let (ChangeStatus::Renamed, Some(old)) = (file.status, &file.old_path) {
                today.insert(old, name);
            }
            if let Some(own) = here.get(name) {
                let known = found.entry(Arc::clone(own)).or_default();
                *known.commits.entry(commit.author).or_default() += 1;
                if file.status == ChangeStatus::Added {
                    known.maker = Some(commit.author);
                }
            }
        }
    }
    found
}

/// The file with the most authors who hardly touched it: how many they are, and the share of the
/// commits that its main author has.
pub(super) fn owners(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let year = year(view)?;
    let files = files(view, year);
    out.looked(OWNERS, files.len() as u64);
    let rated = files.iter().map(|(path, known)| {
        let all: u64 = known.commits.values().sum();
        let most = known.commits.values().copied().max().unwrap_or(0);
        let is_minor = |count: &&u64| **count * 100 < all * MINOR_PERCENT;
        let minor = known.commits.values().filter(is_minor).count() as u64;
        (path, minor, most, all)
    });
    // The path decides last, so that the same history names the same file.
    let worst = rated.min_by_key(|(path, minor, most, all)| {
        (Reverse(*minor), most * 1_000 / all, Arc::clone(path))
    });
    let Some((path, minor, most, all)) = worst else {
        return Ok(());
    };
    let whole = |name| Place {
        path: Some(Arc::clone(path)),
        ..Place::project().named(name)
    };
    let share = Amount::Share {
        part: most,
        whole: all,
    };
    let values = [
        ("minor authors", Value::count(minor)),
        ("commits of the main author", Value::exact(share)),
    ];
    for (name, value) in values {
        out.value(OWNERS, whole(name), Sides::head(value), Rests::OnPlace);
    }
    Ok(())
}

/// 1.098 for the one who made the file.
const MAKER: f64 = 1.098;

/// The formula of the degree of authorship and its two limits, from Avelino and others, "A novel
/// approach for estimating truck factors" (2016).
fn degree(maker: f64, own: u64, others: u64) -> f64 {
    let count = |number: u64| f64::from(u32::try_from(number).unwrap_or(u32::MAX));
    3.293 + maker + 0.164 * count(own) - 0.321 * count(others).ln_1p()
}

/// Who knows a file: at least the constant of the formula, and more than three quarters of what the
/// one who knows it best has.
fn knowing(known: &Known) -> BTreeSet<Author> {
    let all: u64 = known.commits.values().sum();
    let degrees = known.commits.iter().map(|(author, own)| {
        let is_maker = known.maker == Some(*author);
        let maker = if is_maker { MAKER } else { 0.0 };
        (*author, degree(maker, *own, all - own))
    });
    let degrees: Vec<(Author, f64)> = degrees.collect();
    let best = degrees.iter().map(|(_, own)| *own).fold(0.0, f64::max);
    let knows = |(_, own): &(Author, f64)| *own >= 3.293 && *own > 0.75 * best;
    let found = degrees.into_iter().filter(knows);
    found.map(|(author, _)| author).collect()
}

/// How many authors have to leave until more than half of the files of the year have nobody who knows
/// them. Each time the one who knows the most files leaves.
pub(super) fn truck(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let year = year(view)?;
    let mut files: Vec<BTreeSet<Author>> = files(view, year).values().map(knowing).collect();
    out.looked(TRUCK, files.len() as u64);
    if files.is_empty() {
        return Err(Reason::Undefined);
    }
    let mut gone = 0;
    while files.iter().filter(|own| own.is_empty()).count() * 2 <= files.len() {
        let mut counts: BTreeMap<Author, usize> = BTreeMap::new();
        for author in files.iter().flatten() {
            *counts.entry(*author).or_default() += 1;
        }
        view.work().draw(files.len() as u64)?;
        let Some((first, _)) = counts.into_iter().max_by_key(|(_, count)| *count) else {
            break;
        };
        for own in &mut files {
            own.remove(&first);
        }
        gone += 1;
    }
    let value = Sides::head(Value::count(gone));
    out.value(TRUCK, Place::project(), value, Rests::OnPlace);
    Ok(())
}
