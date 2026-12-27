//! The rows `invented-packages` and `undeclared-dependencies`: imports of packages that no manifest
//! names. The first has those that nothing names at all, the second those that are only there
//! because another package needs them.
//!
//! A package counts once for each manifest that should name it, at its first import.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::behind::Behind;
use super::known::{Known, Packages};
use super::names::{Names, package_of};
use super::optional;
use super::steady::Steady;
use crate::counted;
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::{
    FileId, ImportKind, NameId, PathClass, SideSet, SourceFile, SourceLanguage,
};
use crate::engine::{Family, ImportGraph, Project};
use crate::formats::Formats;
use crate::measures::graph::renames;
use crate::measures::meaning::Meaning;
use crate::measures::unread::{Hidden, Unread};
use crate::measures::{Answers, MeasureId, View};

pub(super) const INVENTED: MeasureId = MeasureId("invented-packages");
pub(super) const UNDECLARED: MeasureId = MeasureId("undeclared-dependencies");

/// Folders of tests with such files.
const INPUTS: [&str; 5] = ["__fixtures__", "data", "fixture", "fixtures", "testdata"];

/// The manifest that should name a package, and the package.
type Key<'a> = (Arc<Path>, &'a str);

/// The first import of a package, and whether only tests import it.
#[derive(Clone)]
struct First {
    place: Place,
    is_test: bool,
}

/// Whether a file lists its packages itself. A file with one text on both sides is one file.
type Scripts = HashMap<FileId, bool>;

/// The path, the import, whether it stands in a test, and when it counts.
type Mark<'p> = (&'p Path, NameId, bool, ImportKind);

/// The doubts of one base by package, and what the change left as it was.
type Old<'p, 'a> = (BTreeMap<&'p Key<'a>, HashSet<Mark<'p>>>, &'p Steady<'a>);

/// An import of which nobody can say whether a row would have a finding for it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Doubt<'a> {
    path: &'a Arc<Path>,
    import: NameId,
    known: Known,
    /// It leads out of the project for sure.
    is_outside: bool,
    is_test: bool,
    kind: ImportKind,
    line: u32,
}

impl Doubt<'_> {
    /// True when the import can be a finding of `row`.
    fn is_of(self, row: MeasureId) -> bool {
        match self.known {
            Known::Declared => false,
            // A test makes modules up and replaces them.
            Known::NotDeclared if row == INVENTED => !self.is_test,
            Known::Locked | Known::NotDeclared => row == UNDECLARED && !self.is_outside,
            Known::Nowhere => !self.is_outside && (row == UNDECLARED || !self.is_test),
            Known::Doubtful | Known::Unclear => row == UNDECLARED || !self.is_test,
        }
    }

    /// What a doubt has on both sides, when its file had the path `path` at the base.
    fn mark<'p>(&self, path: &'p Path) -> Mark<'p> {
        counted::add(1);
        (path, self.import, self.is_test, self.kind)
    }

    fn gap(self) -> Gap {
        Place::lines(self.path, LineRange::one(self.line)).gap(Reason::UnclearLink)
    }
}

/// The packages of one side that no manifest names. Two files can know different things about one.
struct Loose<'a> {
    all: BTreeMap<Key<'a>, BTreeMap<Known, First>>,
    doubts: BTreeMap<Key<'a>, Vec<Doubt<'a>>>,
    unread: Hidden<'a>,
    looked: u64,
}

impl<'a> Loose<'a> {
    fn new(
        project: &'a Project,
        (formats, side): (&Formats, SideSet),
        view: &View<'a>,
        scripts: &mut Scripts,
    ) -> Result<Self, Reason> {
        let graph = project.imports(view.work())?;
        let mut packages = Packages::new(formats, view.sources(), side);
        packages.hear(&python_imports(project, graph));
        let mut cache: HashMap<(&Path, &str), Known> = HashMap::new();
        let mut optional: (Option<FileId>, HashSet<u32>) = Default::default();
        let unread = Unread::of(view, (project, side), |file| {
            is_judged(file) && file.language != Some(SourceLanguage::Rust)
        })?;
        let mut loose = Self {
            all: BTreeMap::new(),
            doubts: BTreeMap::new(),
            unread: Hidden::new(view, unread)?,
            looked: 0,
        };
        let outside = graph.outside.iter().map(|own| (own.from, own.import, true));
        let unclear = graph.unresolved.iter().filter(|own| !own.is_inside);
        let unclear = unclear.map(|own| (own.from, own.import, false));
        for (from, row, is_outside) in outside.chain(unclear) {
            let (record, file) = (project.record(from), project.sources().file(from));
            let Some((record, file)) = record.zip(file).filter(|(_, file)| is_judged(file)) else {
                continue;
            };
            let family = Family::of(record.language);
            let import = record.imports.get(row as usize);
            let package = import.and_then(|import| package_of(family, project.name(import.path)));
            let Some((import, package)) = import.zip(package).filter(|_| family != Family::Rust)
            else {
                continue;
            };
            loose.looked += 1;
            view.work().draw(1)?;
            if optional.0 != Some(from) {
                optional = (Some(from), optional::lines(record));
            }
            // Without it the program goes on, and a type leaves no trace in the program.
            if import.kind == ImportKind::TypeOnly || optional.1.contains(&import.line) {
                continue;
            }
            let home = packages.home(family, &file.path);
            let known = cache.entry((home, package));
            let known = *known.or_insert_with(|| packages.of(family, home, package));
            // An import in a function is often for an extra that only some users install. That a
            // package comes over another one is a mistake there too.
            let is_missing = matches!(known, Known::Nowhere | Known::NotDeclared | Known::Doubtful);
            let is_extra = import.kind == ImportKind::Late && is_missing;
            if known == Known::Declared || is_extra {
                continue;
            }
            let key = key_of(&packages, family, &file.path, package);
            let is_test = file.class == PathClass::Test;
            let doubt = Doubt {
                path: &file.path,
                import: import.path,
                known,
                is_outside,
                is_test,
                kind: import.kind,
                line: import.line,
            };
            let is_script = match scripts.get(&from) {
                Some(is_script) => *is_script,
                None => family == Family::Python && names_its_own(view, file)?,
            };
            scripts.insert(from, is_script);
            if is_script {
                continue;
            }
            if [INVENTED, UNDECLARED].iter().any(|id| doubt.is_of(*id)) {
                loose.doubts.entry(key.clone()).or_default().push(doubt);
            }
            if !is_outside {
                continue;
            }
            let first = First {
                place: Place::lines(&file.path, LineRange::one(import.line)),
                is_test,
            };
            loose.add(key, known, first);
        }
        Ok(loose)
    }

    /// The first import outside of tests says more than one in a test before it.
    fn add(&mut self, key: Key<'a>, known: Known, first: First) {
        let before = self.all.get(&key).and_then(|all| all.get(&known));
        let is_said = before.is_some_and(|before| first.is_test || !before.is_test);
        if !is_said {
            self.all.entry(key).or_default().insert(known, first);
        }
    }

    /// Whether `row` would have had a finding for the package at this base. `moved` has the old path
    /// of a manifest.
    fn had(&self, row: MeasureId, key: &Key<'_>, moved: &HashMap<PathBuf, PathBuf>) -> BaseMatch {
        let manifest = moved.get(&*key.0).map_or(&*key.0, PathBuf::as_path);
        let old_key = (Arc::from(manifest), key.1);
        let all = self.all.get(&old_key);
        for (known, first) in all.into_iter().flatten() {
            let is_there = match known {
                // Without a lock it had no name anywhere either.
                Known::Nowhere | Known::NotDeclared => row == UNDECLARED || !first.is_test,
                Known::Locked => row == UNDECLARED,
                Known::Declared | Known::Doubtful | Known::Unclear => false,
            };
            if is_there {
                return BaseMatch::There;
            }
        }
        let mut doubts = self.doubts.get(&old_key).into_iter().flatten();
        if let Some(doubt) = doubts.find(|doubt| doubt.is_of(row)) {
            return BaseMatch::NotKnown(doubt.gap());
        }
        self.unread
            .naming(key.1)
            .map_or(BaseMatch::NotThere, |own| {
                BaseMatch::NotKnown(own.gap.clone())
            })
    }
}

/// The names that Python imports from outside of the project.
fn python_imports(project: &Project, graph: &ImportGraph) -> Names {
    let python = graph.outside.iter().filter(|own| {
        let record = project.record(own.from);
        record.is_some_and(|record| Family::of(record.language) == Family::Python)
    });
    let python: BTreeSet<&str> = python.map(|own| project.name(own.path)).collect();
    Names::of_imports(Family::Python, python.into_iter())
}

/// The manifest that should name `package` for `file`, and the package.
fn key_of<'a>(packages: &Packages<'_>, family: Family, file: &Path, package: &'a str) -> Key<'a> {
    let manifest = packages.around(family, file);
    let manifest = manifest.map_or_else(|| Arc::from(Path::new("")), |near| Arc::clone(&near.path));
    let top = match family {
        Family::Python => package.split('.').next().unwrap_or(package),
        Family::Rust | Family::Script | Family::Go => package,
    };
    (manifest, top)
}

/// True for a script that lists its packages itself
/// (<https://packaging.python.org/en/latest/specifications/inline-script-metadata/>).
fn names_its_own(view: &View<'_>, file: &SourceFile) -> Result<bool, Reason> {
    let mut text = Vec::new();
    view.bytes().read(file, &mut text)?;
    let mut lines = text.split(|byte| *byte == b'\n');
    Ok(lines.any(|line| line.trim_ascii_end() == b"# /// script"))
}

/// False for a file whose imports say nothing about the project: an example in a document, code of
/// somebody else, and code that a test reads as text.
fn is_judged(file: &SourceFile) -> bool {
    let is_input = file
        .path
        .iter()
        .any(|own| INPUTS.iter().any(|name| own == *name));
    match file.class {
        PathClass::Product | PathClass::Setting => true,
        PathClass::Test => !is_input,
        PathClass::Generated | PathClass::Vendored | PathClass::Document => false,
    }
}

/// Names each doubt of the head that can be a new finding. One that stood at a base with the same
/// words, while nothing that gives it a meaning went away, would be an old one.
fn weigh(
    row: MeasureId,
    head: &Loose<'_>,
    bases: &[(Loose<'_>, Steady<'_>)],
    (moved, view): (&HashMap<PathBuf, PathBuf>, &View<'_>),
    out: &mut Answers<'_>,
) {
    let old_of = |path: &Path| {
        moved
            .get(path)
            .cloned()
            .unwrap_or_else(|| path.to_path_buf())
    };
    // One package can have thousands of them.
    let old = bases.iter().map(|(base, steady)| {
        let marks = base.doubts.iter().map(|(key, doubts)| {
            let of_row = doubts.iter().filter(|doubt| doubt.is_of(row));
            (key, of_row.map(|doubt| doubt.mark(doubt.path)).collect())
        });
        (marks.collect(), steady)
    });
    let old: Vec<Old<'_, '_>> = old.collect();
    for (key, doubts) in &head.doubts {
        let old_key = (Arc::from(old_of(&key.0)), key.1);
        let was = |doubt: Doubt<'_>, (marks, steady): &Old<'_, '_>| {
            let is_kept = steady.keeps(view.head().name(doubt.import));
            let marks = marks.get(&old_key).filter(|_| is_kept);
            marks.is_some_and(|marks| marks.contains(&doubt.mark(&old_of(doubt.path))))
        };
        for doubt in doubts.iter().filter(|doubt| doubt.is_of(row)) {
            let reads = SourceLanguage::of(doubt.path).is_some_and(|own| out.reads(row, own));
            if reads && old.iter().any(|base| was(*doubt, base)) {
                out.unknown_before(row, doubt.gap());
            } else if reads {
                out.unknown(row, doubt.gap());
            }
        }
    }
    // One and the same base must have the text and keep its meaning.
    let steady = bases.iter().map(|(_, steady)| steady.keeps_all());
    let steady: Vec<(usize, bool)> = steady.enumerate().collect();
    for own in &head.unread.parts {
        let reads = own
            .file
            .language
            .is_some_and(|language| out.reads(row, language));
        let is_old = steady
            .iter()
            .any(|(at, is_steady)| *is_steady && own.was_at(*at));
        if reads && is_old {
            out.unknown_before(row, own.gap.clone());
        } else if reads {
            out.unknown(row, own.gap.clone());
        }
    }
    if view.list_gaps().next().is_none() {
        out.weighed(row);
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    judge(view, out).map_err(Gap::whole)
}

fn judge(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut scripts = Scripts::new();
    let now = (view.formats()?, SideSet::HEAD);
    let head = Loose::new(view.head(), now, view, &mut scripts)?;
    let bases = view.bases().unwrap_or_default().iter();
    let bases = bases.zip(view.base_formats().unwrap_or_default());
    let bases = bases.enumerate().map(|(at, (base, formats))| {
        Loose::new(base, (formats, SideSet::base(at)), view, &mut scripts)
    });
    let bases: Vec<_> = bases.collect::<Result<_, _>>()?;
    let moved = renames(view.sources());
    let old = view.bases().unwrap_or_default().iter();
    let old = old.zip(view.base_formats().unwrap_or_default()).enumerate();
    let mut behind = Behind::new(view);
    let steady = old.map(|(at, (base, old))| {
        let meaning = Meaning::new(view, base, at);
        let set = (view.sources(), meaning);
        Steady::new(view.formats()?, (old, at), &moved, set, &mut behind)
    });
    let steady: Vec<_> = steady.collect::<Result<_, Reason>>()?;
    let bases: Vec<_> = bases.into_iter().zip(steady).collect();
    for row in [INVENTED, UNDECLARED] {
        out.looked(row, head.looked);
        weigh(row, &head, &bases, (&moved, view), out);
        for (key, known, first) in head
            .all
            .iter()
            .flat_map(|(key, all)| all.iter().map(move |(known, first)| (key, *known, first)))
        {
            // A test makes modules up and replaces them, and with an invented one it fails at once.
            if first.is_test && row == INVENTED {
                continue;
            }
            let package = key.1;
            let text = match known {
                Known::Nowhere if row == INVENTED && key.0.ends_with("go.mod") => {
                    format!("the go.mod around this file does not name {package}")
                }
                Known::Nowhere if row == INVENTED => {
                    format!("no manifest and no lock file names {package}")
                }
                Known::Locked if row == UNDECLARED => {
                    format!("{package} is only there because another package needs it")
                }
                // Without a lock nobody knows whether another package brings it.
                Known::NotDeclared if row == UNDECLARED => {
                    format!("no manifest around this file names {package}")
                }
                // The doubts have those that nobody can judge.
                Known::Doubtful
                | Known::Unclear
                | Known::NotDeclared
                | Known::Declared
                | Known::Locked
                | Known::Nowhere => continue,
            };
            let mut finding = Finding::new(first.place.clone(), text);
            finding.at_base = bases
                .iter()
                .map(|(base, _)| base.had(row, key, &moved))
                .collect();
            out.finding(row, finding);
        }
    }
    Ok(())
}
