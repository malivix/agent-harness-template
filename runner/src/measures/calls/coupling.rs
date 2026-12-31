//! Classify an import by the strongest use of that module.
mod bind;
mod syntax;
mod uses;

use super::{
    Answers, Arc, BaseMatch, FileRecord, FileText, Finding, Gap, HashMap, HashSet, LineRange, Link,
    MeasureId, NAME, NameId, Notes, Path, Place, Project, Reason, RowRef, View, Work, changed,
};
use crate::engine::facts::{FileId, RowId, SourceLanguage};
use crate::measures::shape::functions;
use std::collections::BTreeMap;
pub(super) use syntax::note;
pub(super) const ROW: MeasureId = MeasureId("kind-of-coupling");

#[derive(PartialOrd, Ord, PartialEq, Eq, Clone, Copy, Debug)]
enum Kind {
    Data,
    Stamp,
    Control,
    Common,
    Content,
}

type Edge = (Arc<Path>, Arc<Path>);
#[derive(Default)]
struct Index {
    edges: BTreeMap<Edge, (Kind, u32)>,
    open: BTreeMap<Arc<Path>, Gap>,
    complete: bool,
    examined: u64,
}
impl Index {
    fn add(
        &mut self,
        project: &Project,
        from: &Arc<Path>,
        file: FileId,
        usage: (Kind, u32),
    ) -> Result<(), Reason> {
        let target = project.sources().file(file).ok_or(Reason::PartUnread)?;
        if target.class != super::PathClass::Product || from == &target.path {
            return Ok(());
        }
        self.edges
            .entry((Arc::clone(from), Arc::clone(&target.path)))
            .and_modify(|old| {
                if old.0 < usage.0 || old.0 == usage.0 && old.1 > usage.1 {
                    *old = usage;
                }
            })
            .or_insert(usage);
        Ok(())
    }

    fn record(
        &mut self,
        path: &Arc<Path>,
        writer: &uses::Writer<'_>,
        work: &Work,
    ) -> Result<(), Reason> {
        let project = writer.project;
        let record = writer.record;
        self.examined += 1;
        work.draw((record.calls.len() + record.notes.len()) as u64)?;
        for edge in project.imports(work)?.of(record.file) {
            self.add(
                project,
                path,
                edge.to,
                (Kind::Data, record.imports[edge.import as usize].line),
            )?;
        }
        let links = project.links(work)?;
        for (row, call) in (0u32..).zip(&record.calls) {
            let caller = RowRef {
                file: record.file,
                row,
            };
            if let Link::Certain(at) = links.target(caller)
                && at.file != record.file
            {
                let kind = writer.declarations.call(project, at, caller, work)?;
                self.add(project, path, at.file, (kind, call.line))?;
            }
        }
        for note in record
            .notes_of(NAME)
            .iter()
            .filter(|n| n.kind == syntax::WRITE)
        {
            let name = note.name.ok_or(Reason::PartUnread)?;
            let scope = u32::try_from(note.value).ok().map(RowId::new);
            match writer.write(project.name(name), scope) {
                Ok(Some((file, kind))) => self.add(project, path, file, (kind, note.line))?,
                Ok(None) => {}
                Err(reason) => {
                    self.open.entry(Arc::clone(path)).or_insert_with(|| {
                        Place::lines(path, LineRange::one(note.line)).gap(reason)
                    });
                }
            }
        }
        Ok(())
    }
}

fn inspect(project: &Project, work: &Work) -> Result<Index, Reason> {
    let mut index = Index {
        complete: project.settings().gaps.is_empty(),
        ..Index::default()
    };
    let imports = bind::Imports::new(project, work)?;
    let mut declarations = uses::Declarations::default();
    for product in super::products(project) {
        let (_, record) = product?;
        index.complete &= record.gaps.is_empty();
        declarations.add(project, record, work)?;
    }
    for product in super::products(project) {
        let (path, record) = product?;
        let mut types = HashMap::new();
        work.draw(record.parameters.len() as u64)?;
        for (row, f) in (0u32..).zip(&record.functions) {
            for param in f.parameters.of(&record.parameters) {
                if let (Some(name), Some(ty)) = (param.name, param.written) {
                    types.insert((RowId::new(row), name), ty);
                }
            }
        }
        let names = imports.bind(project, record, work)?;
        let writer = uses::Writer {
            project,
            record,
            names,
            declarations: &declarations,
            types,
        };
        index.record(path, &writer, work)?;
    }
    Ok(index)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let (now, old) = functions::index_sides(view, inspect)?;
    let moves: HashMap<_, _> = changed::moves(view.sources())
        .map(|(a, b)| (b.as_ref(), a))
        .collect();
    let before = |path: &Arc<Path>| {
        moves
            .get(path.as_ref())
            .map_or_else(|| Arc::clone(path), |p| Arc::from(*p))
    };
    out.looked(ROW, now.examined);
    for (path, gap) in now.open {
        if old
            .iter()
            .all(|index| index.open.contains_key(&before(&path)))
            && changed::change_of(view.sources(), &path).is_none()
        {
            out.unknown_before(ROW, gap);
        } else {
            out.unknown(ROW, gap);
        }
    }
    for ((from, to), (kind, line)) in now.edges {
        let label = match kind {
            Kind::Common => "common coupling by changing shared state",
            Kind::Content => "content coupling by writing a private field",
            Kind::Data | Kind::Control | Kind::Stamp => continue,
        };
        let pair = (before(&from), before(&to));
        let text = format!(
            "This creates {label} in {}. Could that module own the change?",
            to.display()
        );
        let mut hit = Finding::new(Place::lines(&from, LineRange::one(line)), text);
        for index in &old {
            let known = index
                .edges
                .get(&pair)
                .is_some_and(|(previous, _)| *previous >= kind);
            hit.at_base.push(super::at_base(
                BaseMatch::from(known),
                index.open.get(&pair.0),
            ));
        }
        out.finding(ROW, hit);
    }
    if view.all_files_available() && now.complete && old.iter().all(|index| index.complete) {
        out.weighed(ROW);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::measures::{Catalog, Unit, UnitName};
    use crate::parsers::facts::{Beside, Case};

    #[derive(Debug)]
    struct Capture(std::sync::OnceLock<Vec<Kind>>);
    impl Unit for Capture {
        fn name(&self) -> UnitName {
            NAME
        }
        fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
            note(file, notes)
        }
        fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
            let index = inspect(view.head(), view.work())?;
            for gap in index.open.into_values() {
                out.unknown(ROW, gap);
            }
            let kinds = index
                .edges
                .values()
                .map(|(kind, _)| *kind)
                .collect::<Vec<_>>();
            self.0
                .set(kinds)
                .map_err(|_duplicate| Reason::NotReported)?;
            out.looked(ROW, index.examined);
            out.weighed(ROW);
            Ok(())
        }
    }

    fn classify(module: &str, caller: &str, expected: Kind) {
        let files = [
            ("calc.py".to_owned(), module.to_owned()),
            ("ui.py".to_owned(), caller.to_owned()),
        ]
        .into_iter()
        .collect();
        let example = Case {
            files,
            base: Some(BTreeMap::new()),
            ..Case::default()
        };
        let catalog = Catalog::load().unwrap();
        let row = catalog.find("kind-of-coupling").unwrap();
        let scan = Capture(std::sync::OnceLock::new());
        let result = example.judge(row, &scan, Beside::NOTHING).unwrap();
        assert_eq!(scan.0.get().unwrap(), &[expected]);
        assert!(
            matches!(result.outcome, crate::engine::answer::Outcome::Clear { .. }),
            "{:?}",
            result.outcome
        );
    }
    #[test]
    fn only_a_literal_selecting_a_branch_is_control() {
        let select = "def choose(enabled):\n    if enabled: return 1\n    return 0";
        classify(
            select,
            "from calc import choose\nvalue=choose(True)",
            Kind::Control,
        );
        classify(
            "def choose(enabled): return enabled",
            "from calc import choose\nvalue=choose(True)",
            Kind::Data,
        );
        classify(
            select,
            "from calc import choose\ndef run(x): return choose(x)",
            Kind::Data,
        );
    }
    #[test]
    fn passing_a_whole_declared_record_is_stamp() {
        classify(
            "class Point:\n    x=1\ndef show(pos:Point): return pos.x",
            "from calc import show\ndef render(p): return show(p)",
            Kind::Stamp,
        );
    }
    #[test]
    fn content_wins_over_a_global_assignment() {
        classify(
            "class Point:\n    _x=0\npos=Point()\nn=0",
            "import calc\ncalc.n=4\ncalc.pos._x=7",
            Kind::Content,
        );
    }
}
