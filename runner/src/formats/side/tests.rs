//! Which files of a side reach a reader, and what the joined files give for imports.

mod cargo;
mod python;
mod script;
mod world;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::project_settings;
use super::read_side;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{
    ByteOrigin, Change, FactGroup, FactSet, FileLook, PathClass, SideSet, SourceFile, SourceSet,
};
use crate::engine::{ByteSource, Work};

#[derive(Debug)]
struct Bytes;

impl ByteSource for Bytes {
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        into.clear();
        match file.size {
            0 => return Err(Reason::Unreadable),
            1 => into.push(0xff),
            _ => into.extend_from_slice(b"[package]"),
        }
        Ok(())
    }
}

fn set() -> SourceSet {
    let file = |path: &str, side, size| SourceFile {
        path: Arc::from(Path::new(path)),
        language: None,
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side,
        origin: ByteOrigin::Disk,
        size,
        look: FileLook::Unknown,
    };
    SourceSet {
        root: PathBuf::new(),
        files: vec![
            file("a/Cargo.toml", SideSet::HEAD, 9),
            file("a/Cargo.toml", SideSet::base(0), 9),
            file("b/Cargo.toml", SideSet::HEAD, 0),
            file("c/Cargo.toml", SideSet::HEAD, 1),
            file("main.rs", SideSet::HEAD, 0),
        ],
        gaps: Vec::new(),
        modules: Vec::new(),
        change: Change {
            head: None,
            bases: Err(Reason::NoMergeBase),
            files: Vec::new(),
            commits: Vec::new(),
        },
    }
}

fn gap(path: &str, reason: Reason) -> Gap {
    Gap::file(&Arc::from(Path::new(path)), reason)
}

#[test]
fn each_file_of_the_side_is_read_or_named() {
    let work = Work::new(1_000, None, FactSet::ALL);
    let head = read_side(&set(), SideSet::HEAD, &Bytes, &work, 1);
    let expected = [
        gap("a/Cargo.toml", Reason::UnknownForm),
        gap("b/Cargo.toml", Reason::Unreadable),
        gap("c/Cargo.toml", Reason::NotText),
    ];
    assert_eq!(head.gaps, expected);
    let base = read_side(&set(), SideSet::base(0), &Bytes, &work, 1);
    assert_eq!(base.gaps, [gap("a/Cargo.toml", Reason::UnknownForm)]);
}

#[test]
fn work_that_stopped_names_the_files_that_are_left() {
    let work = Work::new(1, None, FactSet::ALL);
    let head = read_side(&set(), SideSet::HEAD, &Bytes, &work, 1);
    let reasons: Vec<Reason> = head.gaps.iter().map(|gap| gap.reason).collect();
    assert_eq!(reasons, [Reason::WorkLimit; 3]);
}

#[test]
fn settings_that_nobody_read_are_not_empty_settings() {
    let work = Work::new(1_000, None, FactSet::ALL);
    let formats = read_side(&set(), SideSet::HEAD, &Bytes, &work, 1);
    let settings = project_settings(&formats, &set(), SideSet::HEAD);
    let expected = [
        gap("a/Cargo.toml", Reason::UnknownForm),
        gap("b/Cargo.toml", Reason::Unreadable),
        gap("c/Cargo.toml", Reason::NotText),
    ];
    assert_eq!(
        (settings.gaps, settings.packages),
        (expected.to_vec(), vec![])
    );
}

/// A run reads what its due rows need and nothing else.
#[test]
fn only_the_files_of_the_needed_facts_are_read() {
    let paths = [
        "a.css",
        "a.md",
        "a.sql",
        "a.toml",
        "b.json",
        "Cargo.lock",
        "Cargo.toml",
        "ci.yml",
        "setup.cfg",
    ];
    let read = |more: &[&str], groups: &[FactGroup]| {
        let mut set = set();
        let file = set.files.swap_remove(2);
        let all = paths.iter().chain(more);
        set.files = all
            .map(|path| SourceFile {
                path: Arc::from(Path::new(path)),
                ..file.clone()
            })
            .collect();
        let work = Work::new(1_000, None, FactSet::of(groups));
        // None can be read, so each file that is asked for is a gap.
        let gaps = read_side(&set, SideSet::HEAD, &Bytes, &work, 1).gaps;
        let asked = gaps.iter().map(|gap| gap.path.display().to_string());
        asked.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(read(&[], &[FactGroup::Tree]), "");
    assert_eq!(read(&[], &[FactGroup::Documents]), "a.md");
    assert_eq!(
        read(&[], &[FactGroup::Settings]),
        "a.toml b.json Cargo.toml setup.cfg"
    );
    assert_eq!(read(&[], &[FactGroup::Imports]), "Cargo.toml setup.cfg");
    let links = read(&["tsconfig.json"], &[FactGroup::Links]);
    assert_eq!(links, "b.json Cargo.toml setup.cfg tsconfig.json");
    let formats = "a.css a.sql a.toml b.json Cargo.lock Cargo.toml ci.yml setup.cfg";
    assert_eq!(read(&[], &[FactGroup::Formats]), formats);
}
