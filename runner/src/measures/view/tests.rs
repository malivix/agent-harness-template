//! A unit that drops the errors of its view.

use std::path::PathBuf;
use std::sync::Arc;

use super::super::{Answers, Catalog, MeasureId, RowReport, ViewParts};
use super::View;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{
    Change, FactSet, FileId, FileRecord, ImportName, SourceFile, SourceLanguage, SourceSet,
};
use crate::engine::{
    ByteSource, NameTable, Project, ProjectParts, ProjectSettings, Reading, Unread, Work,
    WorkCounts,
};

const LENGTH: MeasureId = MeasureId("lines-of-code");
const CYCLE: MeasureId = MeasureId("new-dependency-cycle");

#[derive(Debug)]
struct NoBytes;

impl ByteSource for NoBytes {
    fn read(&self, _file: &SourceFile, _into: &mut Vec<u8>) -> Result<(), Reason> {
        Err(Reason::Unreadable)
    }
}

fn reading() -> Reading {
    let sources = Arc::new(SourceSet {
        root: PathBuf::new(),
        files: Vec::new(),
        gaps: Vec::new(),
        modules: Vec::new(),
        change: Change {
            head: None,
            bases: Err(Reason::NoMergeBase),
            files: Vec::new(),
            commits: Vec::new(),
        },
    });
    // More rows than the tokens of the project pay for: a join over them stops, and nothing else.
    let mut names = NameTable::default();
    let text = names.add("a").unwrap();
    let name = ImportName {
        name: text,
        here: text,
    };
    let parts = ProjectParts {
        sources: Arc::clone(&sources),
        records: vec![Arc::new(FileRecord {
            import_names: vec![name; 200_000].into(),
            ..FileRecord::empty(FileId(0), SourceLanguage::Rust)
        })],
        names: Arc::new(names),
        kept: Vec::new(),
        pairs: Vec::new(),
        settings: ProjectSettings::default(),
    };
    Reading {
        sources,
        head: Project::new(parts, 40),
        bases: Err(Reason::NoMergeBase),
        gaps: Unread::default(),
        counts: WorkCounts::default(),
    }
}

/// The reports of two rows after a unit called `ask`, dropped its errors and said that it looked.
fn after(ask: impl FnOnce(&View<'_>)) -> Vec<RowReport> {
    let reading = reading();
    let none = Reason::UndeclaredFact;
    let parts = ViewParts {
        reading: &reading,
        bytes: &NoBytes,
        catalog: Err(none),
        history: Err(none),
        patches: None,
        year: Err(none),
        fixes: Err(none),
        formats: Err(none),
        base_formats: Err(none),
        declared: Err(none),
        base_declared: Err(none),
        evidence: &[],
        runs: Err(none),
        marks: Err(none),
        task: Err(none),
        fixtures: Err(none),
    };
    let catalog = Catalog::load().unwrap();
    let rows = [LENGTH, CYCLE].map(|row| catalog.find(row.0).unwrap());
    let facts = rows
        .iter()
        .fold(FactSet::default(), |all, row| all.with(row.facts));
    let view = View::new(parts, Work::new(100, None, facts));
    let mut answers = Answers::new(&rows);
    answers.looked(LENGTH, 1);
    answers.looked(CYCLE, 1);
    ask(&view);
    answers.finish(Ok(()), view.work())
}

#[test]
fn a_join_that_failed_is_a_gap_of_the_rows_that_need_it() {
    let reports = after(|view| {
        let asked = view.head().imports(view.work());
        assert_eq!(asked.unwrap_err(), Reason::WorkLimit);
        assert_eq!(view.work().stopped(), None);
    });
    assert_eq!(reports[0].answers.gaps, []);
    assert_eq!(reports[1].answers.gaps, [Gap::whole(Reason::WorkLimit)]);
}

#[test]
fn a_base_that_is_missing_leaves_the_head_alone() {
    let reports = after(|view| {
        assert_eq!(view.bases().unwrap_err(), Reason::NoMergeBase);
    });
    let cycle = &reports[1].answers;
    assert_eq!(cycle.gaps, []);
    assert_eq!(cycle.base_fault, Some(Reason::NoMergeBase));
}
