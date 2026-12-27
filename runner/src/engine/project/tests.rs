//! A project made by hand.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::answer::Reason;
use super::super::facts::{
    ByteOrigin, Change, FactGroup, FactSet, FileId, FileLook, FileRecord, PathClass, RowRef,
    SideSet, SourceFile, SourceLanguage, SourceSet,
};
use super::super::{NameTable, ProjectParts, ProjectSettings, Work};
use super::Project;

fn project() -> Project {
    let file = |path: &str| SourceFile {
        path: Arc::from(Path::new(path)),
        language: SourceLanguage::of(Path::new(path)),
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side: SideSet::HEAD,
        origin: ByteOrigin::Disk,
        size: 1,
        look: FileLook::Unknown,
    };
    let sources = SourceSet {
        root: PathBuf::new(),
        files: vec![file("a.rs"), file("b.md"), file("c.rs")],
        gaps: Vec::new(),
        modules: Vec::new(),
        change: Change {
            head: None,
            bases: Err(Reason::NoMergeBase),
            files: Vec::new(),
            commits: Vec::new(),
        },
    };
    let record = |number| Arc::new(FileRecord::empty(FileId(number), SourceLanguage::Rust));
    let mut names = NameTable::default();
    names.add("total").unwrap();
    let parts = ProjectParts {
        sources: Arc::new(sources),
        records: vec![record(2), record(0)],
        names: Arc::new(names),
        kept: Vec::new(),
        pairs: Vec::new(),
        settings: ProjectSettings::default(),
    };
    Project::new(parts, 40)
}

#[test]
fn records_are_found_by_file() {
    let project = project();
    assert_eq!(project.records()[0].file, FileId(0));
    assert!(project.record(FileId(2)).is_some());
    assert!(project.record(FileId(1)).is_none());
    assert!(project.function(RowRef::top(FileId(0))).is_none());
    let total = project.find("total").unwrap();
    assert_eq!(project.name(total), "total");
}

#[test]
fn a_join_needs_its_declaration() {
    let project = project();
    let work = |groups: &[FactGroup]| Work::new(1_000, None, FactSet::of(groups));
    let undeclared = Err(Reason::UndeclaredFact);
    assert_eq!(project.imports(&work(&[])).map(|_| ()), undeclared);
    assert_eq!(project.kept(&work(&[])).map(|_| ()), undeclared);
    assert_eq!(
        project.links(&work(&[FactGroup::Imports])).map(|_| ()),
        undeclared
    );
    let kept = project.kept(&work(&[FactGroup::DefUse])).unwrap();
    assert_eq!(kept.len(), 0);
}
