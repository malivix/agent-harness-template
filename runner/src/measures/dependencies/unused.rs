//! The row `unused-dependencies`: a package that a manifest names for the program and that nothing
//! uses, since this change.
//!
//! It looks only at what the change can have made unused: a package that a manifest names now and
//! did not name before, or one whose last import is gone. So the search through all text, which
//! must see every other way to use a package, almost never runs.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::behind::{Behind, Shift};
use super::known::{Known, Packages, family_of};
use super::names::{Fit, Names, modules_of, package_of};
use crate::engine::Family;
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::{NameFlags, PathClass, SideSet, SourceFile};
use crate::formats::{Dependency, DependencyKind, FormatKind, Formats, Manifest};
use crate::measures::changed::is_changed;
use crate::measures::graph::renames;
use crate::measures::meaning::is_same_at;
use crate::measures::unread::{Hidden, Unread};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("unused-dependencies");

/// A package that a manifest names for the program.
#[derive(Clone, Copy)]
struct Wanted<'a> {
    family: Family,
    manifest: &'a Manifest,
    /// Its name in an import.
    name: &'a str,
    need: &'a Dependency,
}

/// The packages of one side: what its code names, and what its manifests want for the program.
struct Needs<'a> {
    /// What the imports that lead out of the project want, and in Rust each name in the code.
    names: BTreeMap<Family, Names>,
    /// What the imports want of which nobody can say whether they lead out of the project.
    unclear: BTreeMap<Family, Names>,
    /// The paths of both, as they are written.
    paths: BTreeSet<(Family, &'a str)>,
    wanted: Vec<Wanted<'a>>,
    /// The manifest and the name of each of them.
    keys: BTreeSet<(&'a Path, &'a str)>,
    /// An import of Python that no package fits. A package without a use may bring it.
    has_stranger: bool,
}

impl<'a> Needs<'a> {
    fn new(
        project: &'a Project,
        (formats, side): (&'a Formats, SideSet),
        view: &View<'a>,
    ) -> Result<Self, Reason> {
        let packages = Packages::new(formats, view.sources(), side);
        let mut names: BTreeMap<Family, BTreeSet<&str>> = BTreeMap::new();
        let mut strangers: BTreeSet<(&Path, &str)> = BTreeSet::new();
        let graph = project.imports(view.work())?;
        let mut unclear: BTreeMap<Family, BTreeSet<&str>> = BTreeMap::new();
        for own in graph.unresolved.iter().filter(|own| !own.is_inside) {
            let record = project.record(own.from);
            let import = record.and_then(|record| {
                let import = record.imports.get(own.import as usize)?;
                Some((Family::of(record.language), project.name(import.path)))
            });
            if let Some((family, path)) = import {
                unclear.entry(family).or_default().insert(path);
            }
        }
        for own in &graph.outside {
            let (record, file) = (project.record(own.from), project.sources().file(own.from));
            let Some((record, file)) = record.zip(file) else {
                continue;
            };
            let family = Family::of(record.language);
            let path = project.name(own.path);
            names.entry(family).or_default().insert(path);
            if family == Family::Python {
                let home = packages.home(family, &file.path);
                strangers.extend(package_of(family, path).map(|path| (home, path)));
            }
        }
        let has_stranger = strangers.iter().any(|(home, path)| {
            let known = packages.of(Family::Python, home, path);
            !matches!(known, Known::Declared | Known::Locked)
        });
        // `serde_json::to_string()` needs no import.
        let crates = packages.manifests(Family::Rust).into_iter();
        let crates = crates.flat_map(|own| own.imported().map(|(name, _)| name.replace('-', "_")));
        let crates: BTreeSet<_> = crates.filter_map(|name| project.find(&name)).collect();
        for record in project.records() {
            view.work().draw(1 + record.name_uses.len() as u64)?;
            if Family::of(record.language) != Family::Rust {
                continue;
            }
            let uses = record.name_uses.iter();
            let uses = uses
                .filter(|own| own.flags().has(NameFlags::PLAIN) && crates.contains(&own.name()));
            let uses = uses.map(|own| project.name(own.name()));
            names.entry(Family::Rust).or_default().extend(uses);
        }
        let mut wanted = Vec::new();
        for family in Family::ALL {
            for manifest in packages.manifests(family) {
                let needs = manifest.imported();
                let needs =
                    needs.filter(|(_, need)| need.kind == DependencyKind::Normal && !need.is_local);
                wanted.extend(needs.map(|(name, need)| Wanted {
                    family,
                    manifest,
                    name,
                    need,
                }));
            }
        }
        let paths = names.iter().chain(&unclear);
        let paths = paths.flat_map(|(family, paths)| paths.iter().map(|path| (*family, *path)));
        let paths = paths.collect();
        let keys = wanted.iter();
        let keys = keys.map(|own| (&*own.manifest.path, own.name));
        Ok(Self {
            names: names_in(names),
            unclear: names_in(unclear),
            paths,
            keys: keys.collect(),
            wanted,
            has_stranger,
        })
    }

    /// An import without a clear target may use a package.
    fn may_use(&self, family: Family, name: &str) -> bool {
        let names = self.unclear.get(&family);
        names.is_some_and(|names| names.fit_package(name) != Fit::No)
    }

    /// True when an import of this base has no other of its kind in `now`. In Rust a use needs none,
    /// and only the names of known packages are kept.
    fn has_lost(&self, family: Family, now: &Self) -> bool {
        let mut paths = self.paths.iter().filter(|own| own.0 == family);
        family == Family::Rust || paths.any(|own| !now.paths.contains(own))
    }

    /// How the code uses a package.
    fn uses(&self, family: Family, name: &str) -> Fit {
        let names = self.names.get(&family);
        names.map_or(Fit::No, |names| names.fit_package(name))
    }
}

fn names_in(all: BTreeMap<Family, BTreeSet<&str>>) -> BTreeMap<Family, Names> {
    let names = all.into_iter().map(|(family, paths)| {
        let firsts = paths.into_iter().map(|path| match family {
            Family::Rust | Family::Script => package_of(family, path).unwrap_or(path),
            Family::Python | Family::Go => path,
        });
        (family, Names::of_imports(family, firsts))
    });
    names.collect()
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    judge(view, out).map_err(Gap::whole)
}

/// One merge base.
struct Past<'a> {
    needs: Needs<'a>,
    formats: &'a Formats,
    /// What was not read there and is another text now.
    unread: Hidden<'a>,
}

impl<'a> Past<'a> {
    fn new(
        view: &View<'a>,
        (base, side): (&'a Project, SideSet),
        formats: &'a Formats,
    ) -> Result<Self, Reason> {
        Ok(Self {
            needs: Needs::new(base, (formats, side), view)?,
            formats,
            // The text of a version that is still here is a use at the head too.
            unread: Hidden::new(view, Unread::of(view, (base, side), is_changed)?)?,
        })
    }

    /// Whether `own` had no use here. `old` is the path of its manifest here.
    fn had(
        &self,
        (own, words): (&Wanted<'_>, &BTreeSet<String>),
        old: &Path,
        head: &Needs<'_>,
    ) -> BaseMatch {
        let (base, name) = (&self.needs, own.name);
        if !base.keys.contains(&(old, name)) {
            let gap = self.formats.gaps.iter().find(|gap| *gap.path == *old);
            return gap.map_or(BaseMatch::NotThere, |gap| BaseMatch::NotKnown(gap.clone()));
        }
        let use_there = base.uses(own.family, name);
        if use_there == Fit::Yes {
            return BaseMatch::NotThere;
        }
        let mut words = words.iter();
        let unread = self.unread.dark();
        let unread = unread.or_else(|| words.find_map(|word| self.unread.naming(word)));
        if let Some(part) = unread {
            return BaseMatch::NotKnown(part.gap.clone());
        }
        // The same doubt on both sides is no news.
        let is_gone = use_there == Fit::Maybe && head.uses(own.family, name) == Fit::No;
        let may_be_gone = base.may_use(own.family, name) && !head.may_use(own.family, name);
        if is_gone || may_be_gone {
            let place = Place::lines(&own.manifest.path, LineRange::one(own.need.line));
            return BaseMatch::NotKnown(place.gap(Reason::UnclearLink));
        }
        BaseMatch::There
    }

    /// True when no use of a package of `family` can have gone away since.
    fn keeps(&self, family: Family, head: &Needs<'_>) -> bool {
        let language = |part: &Unread<'_>| part.file.language.map(Family::of);
        let is_hidden = self
            .unread
            .parts
            .iter()
            .any(|part| language(part) == Some(family));
        !is_hidden && !self.needs.has_lost(family, head)
    }
}

/// Names each import of the head that may lead out of the project and has no clear target. It may use
/// a package that a manifest names. [`Past::had`] and [`search`] have what is new in that.
fn name_imports(view: &View<'_>, head: &Needs<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let project = view.head();
    let families: BTreeSet<Family> = head.wanted.iter().map(|own| own.family).collect();
    for own in &project.imports(view.work())?.unresolved {
        view.work().draw(1)?;
        let record = project.record(own.from);
        let is_wanted =
            record.is_some_and(|record| families.contains(&Family::of(record.language)));
        if is_wanted && !own.is_inside {
            out.unknown_before(ROW, own.gap(project));
        }
    }
    Ok(())
}

/// Names each manifest that was not read and may declare a package that nothing uses now. The same
/// manifest did so before, unless a use went away or a file that it points to names something else.
fn weigh_manifests(
    view: &View<'_>,
    head: &Needs<'_>,
    bases: &[Past<'_>],
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    let gaps = view.formats()?.gaps.iter();
    let gaps: Vec<&Gap> = gaps.filter(|gap| is_manifest(&gap.path)).collect();
    let open: HashSet<&Path> = gaps.iter().map(|gap| &*gap.path).collect();
    let files = view.sources().files.iter();
    let files = files.filter(|file| open.contains(&*file.path) && file.side.has(SideSet::HEAD));
    let files: HashMap<&Path, &SourceFile> = files.map(|file| (&*file.path, file)).collect();
    // The answer is the same for each manifest of a family.
    let mut kept: BTreeMap<(Family, usize), bool> = BTreeMap::new();
    let mut behind = Behind::new(view);
    for gap in gaps {
        let own = files.get(&*gap.path).zip(family_of(&gap.path));
        let mut is_old = false;
        for (at, base) in bases.iter().enumerate() {
            let is_kept = own.is_some_and(|(file, family)| {
                let keeps = || base.keeps(family, head);
                is_same_at(file, at) && *kept.entry((family, at)).or_insert_with(keeps)
            });
            is_old |= is_kept && behind.shift(&gap.path, at)? == Shift::Same;
        }
        if is_old {
            out.unknown_before(ROW, gap.clone());
        } else {
            out.unknown(ROW, gap.clone());
        }
    }
    Ok(())
}

fn judge(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let head = Needs::new(view.head(), (view.formats()?, SideSet::HEAD), view)?;
    out.looked(ROW, head.wanted.len() as u64);
    let bases = view.bases()?.iter().zip(view.base_formats()?).enumerate();
    let bases =
        bases.map(|(at, (base, formats))| Past::new(view, (base, SideSet::base(at)), formats));
    let bases: Vec<_> = bases.collect::<Result<_, _>>()?;
    let moved = renames(view.sources());
    weigh_manifests(view, &head, &bases, out)?;
    name_imports(view, &head, out)?;
    let dark: Vec<_> = bases.iter().filter_map(|base| base.unread.dark()).collect();
    let mut is_hidden = false;
    let mut found: Vec<Finding> = Vec::new();
    let mut names = Sought::default();
    let mut peers: (Option<&Path>, HashSet<String>) = Default::default();
    for own in &head.wanted {
        view.work().draw(1)?;
        let (path, name) = (&own.manifest.path, own.name);
        let use_here = head.uses(own.family, name);
        if use_here == Fit::Yes || is_of_tool(own.family, name) {
            continue;
        }
        let old = moved.get(&**path).map_or(&**path, PathBuf::as_path);
        let words = names_of(own);
        let at_base = bases.iter().map(|base| base.had((own, &words), old, &head));
        let at_base: Vec<BaseMatch> = at_base.collect();
        // It had no use before either.
        if at_base.contains(&BaseMatch::There) {
            continue;
        }
        // Every package may have been used in a text that nobody has. That is one doubt for all of
        // them, and no reason to look for each in the whole project.
        let is_dark = |gap: &Gap| dark.iter().any(|part| part.gap == *gap);
        if at_base
            .iter()
            .any(|was| matches!(was, BaseMatch::NotKnown(gap) if is_dark(gap)))
        {
            is_hidden = true;
            continue;
        }
        if peers.0 != Some(&**path) {
            peers = (Some(&**path), peers_of(view, own.manifest)?);
        }
        if peers.1.contains(name) {
            continue;
        }
        let place = Place::lines(path, LineRange::one(own.need.line));
        let text = format!("nothing uses {}", own.need.name);
        let mut finding = Finding::new(place, text);
        let may_be_stranger = own.family == Family::Python && head.has_stranger;
        finding.links.doubtful = u64::from(use_here == Fit::Maybe || may_be_stranger);
        finding.at_base = at_base;
        for word in words {
            names.add(&word, found.len(), (path, own.need.line));
        }
        found.push(finding);
    }
    for part in dark.iter().filter(|_| is_hidden) {
        out.unknown(ROW, part.gap.clone());
    }
    if !found.is_empty() {
        search(view, &names, &mut found)?;
    }
    for finding in found {
        out.finding(ROW, finding);
    }
    // The search went through each text, read or not, so the findings have all doubts about a use.
    if view.list_gaps().next().is_none() {
        out.weighed(ROW);
    }
    Ok(())
}

fn is_manifest(path: &Path) -> bool {
    FormatKind::of(path) == Some(FormatKind::Manifest)
}

/// True for a package that serves a tool, which finds it without a word in the code: types for the
/// compiler, and what pytest loads by itself.
fn is_of_tool(family: Family, name: &str) -> bool {
    match family {
        Family::Script => name.starts_with("@types/"),
        Family::Python => name.starts_with("pytest-"),
        Family::Rust | Family::Go => false,
    }
}

/// The ways to write a package in a setting, a command or a text of code.
fn names_of(own: &Wanted<'_>) -> BTreeSet<String> {
    let mut names = BTreeSet::from([own.name.to_owned(), own.need.name.clone()]);
    if matches!(own.family, Family::Rust | Family::Python) {
        for name in names.clone() {
            names.extend([name.replace('-', "_"), name.replace(['-', '_'], ".")]);
        }
    }
    if own.family == Family::Python {
        names.extend(modules_of(own.name).map(str::to_owned));
    }
    names
}

/// The names to look for in all text at once, so that a text is read once for any number of them.
/// Each stands under its longest part without a sign such as `/`: a name in a text has that part as
/// a whole word.
#[derive(Default)]
struct Sought<'a> {
    by_word: HashMap<String, Vec<Name<'a>>>,
}

struct Name<'a> {
    text: String,
    /// Where the word starts in it.
    word: usize,
    finding: usize,
    /// The line of the manifest that declares the package.
    own: (&'a Path, u32),
}

impl<'a> Sought<'a> {
    fn add(&mut self, name: &str, finding: usize, own: (&'a Path, u32)) {
        let text = name.to_ascii_lowercase();
        if let Some((word, part)) = parts(&text).max_by_key(|(_, part)| part.len()) {
            let part = part.to_owned();
            self.by_word.entry(part).or_default().push(Name {
                text,
                word,
                finding,
                own,
            });
        }
    }

    /// Puts the findings whose package `text` names into `named`.
    fn find(&self, path: &Path, text: &str, named: &mut BTreeSet<usize>) {
        let text = text.to_ascii_lowercase();
        for (number, line) in (1..).zip(text.lines()) {
            // The line that declares a package says each name once.
            let mut declared: HashSet<(usize, &str)> = HashSet::new();
            let words = parts(line).flat_map(|(start, word)| {
                let names = self.by_word.get(word).into_iter().flatten();
                names.filter(move |name| name.is_at(line, start))
            });
            for name in words {
                let is_own = (path, number) == name.own;
                if !(is_own && declared.insert((name.finding, &name.text))) {
                    named.insert(name.finding);
                }
            }
        }
    }
}

impl Name<'_> {
    /// True when the word at `start` of `line` is the one in this name, and the whole name is there
    /// and is no part of a longer one.
    fn is_at(&self, line: &str, start: usize) -> bool {
        let start = start.checked_sub(self.word);
        let halves = start.and_then(|start| line.split_at_checked(start));
        halves.is_some_and(|(before, rest)| {
            let behind = rest.strip_prefix(&self.text);
            !before.ends_with(is_part) && behind.is_some_and(|next| !next.starts_with(is_part))
        })
    }
}

fn is_part(sign: char) -> bool {
    sign.is_alphanumeric() || matches!(sign, '-' | '_')
}

/// The words of `text`, each with its start.
fn parts(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut next = 0;
    text.split(|sign| !is_part(sign)).filter_map(move |part| {
        // Each sign between two words is a part of its own, and only its length is open.
        let start = next;
        let sign = text[start + part.len()..].chars().next();
        next = start + part.len() + sign.map_or(0, char::len_utf8);
        (!part.is_empty()).then_some((start, part))
    })
}

/// Adds a doubtful use for each other text that has the name of a package. Documents only speak of
/// it, and a lock names all packages.
fn search(view: &View<'_>, names: &Sought<'_>, found: &mut [Finding]) -> Result<(), Reason> {
    // Nobody reads what stands in a submodule, and it can use every package.
    if !view.sources().modules.is_empty() {
        for finding in &mut *found {
            finding.links.doubtful += 1;
        }
    }
    let mut text = Vec::new();
    for file in &view.sources().files {
        let kind = FormatKind::of(&file.path);
        let is_spoken = matches!(kind, Some(FormatKind::Lock | FormatKind::Document));
        if !file.side.has(SideSet::HEAD) || is_spoken || file.class == PathClass::Document {
            continue;
        }
        view.work().draw(1 + file.size / 8)?;
        // An old link leads to a file of this list or out of the project.
        let is_link = file.look.is_link();
        if is_link && (file.language.is_none() || !is_changed(file)) {
            continue;
        }
        let mut named = BTreeSet::new();
        if !is_link && view.bytes().read(file, &mut text).is_ok() {
            names.find(&file.path, &String::from_utf8_lossy(&text), &mut named);
        } else {
            named.extend(0..found.len());
        }
        for at in named {
            if let Some(finding) = found.get_mut(at) {
                finding.links.doubtful += 1;
            }
        }
    }
    Ok(())
}

/// The names in `peerDependencies` of a `package.json`: whoever installs the package brings them.
fn peers_of(view: &View<'_>, manifest: &Manifest) -> Result<HashSet<String>, Reason> {
    if !manifest.path.ends_with("package.json") {
        return Ok(HashSet::new());
    }
    let mut files = view.sources().files.iter();
    let file = files.find(|file| file.path == manifest.path && file.side.has(SideSet::HEAD));
    let mut text = Vec::new();
    view.bytes()
        .read(file.ok_or(Reason::Unreadable)?, &mut text)?;
    let whole: serde_json::Value =
        serde_json::from_slice(&text).map_err(|_error| Reason::UnknownForm)?;
    let peers = whole
        .get("peerDependencies")
        .and_then(|own| own.as_object());
    Ok(peers
        .into_iter()
        .flatten()
        .map(|(name, _)| name.clone())
        .collect())
}
