//! A project of texts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::engine::answer::Reason;
use crate::engine::facts::{
    ByteOrigin, Change, FactSet, FileLook, PathClass, SideSet, SourceFile, SourceSet,
};
use crate::engine::{ByteSource, ProjectSettings, Work};
use crate::formats::{Formats, project_settings, read_side};

#[derive(Debug)]
struct Texts(HashMap<PathBuf, String>);

impl ByteSource for Texts {
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        into.clear();
        let text = self.0.get(&*file.path).ok_or(Reason::Unreadable)?;
        into.extend_from_slice(text.as_bytes());
        Ok(())
    }
}

/// Reads the formats of these files and puts them in the form for imports.
pub(super) fn world(files: &[(&str, &str)]) -> (Formats, ProjectSettings) {
    let mut paths: Vec<&str> = files.iter().map(|(path, _)| *path).collect();
    paths.sort_unstable();
    settings_of(files, &set_of(&paths, SideSet::HEAD))
}

/// As [`world`], with files that stand only on the side of the base.
pub(super) fn world_with_old(files: &[(&str, &str)], old: &[&str]) -> (Formats, ProjectSettings) {
    let paths: Vec<&str> = files.iter().map(|(path, _)| *path).collect();
    let mut set = set_of(&paths, SideSet::HEAD);
    set.files.extend(set_of(old, SideSet::base(0)).files);
    settings_of(files, &set)
}

fn set_of(paths: &[&str], side: SideSet) -> SourceSet {
    let sources = paths.iter().map(|path| SourceFile {
        path: Arc::from(Path::new(path)),
        language: None,
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side,
        origin: ByteOrigin::Disk,
        size: 1,
        look: FileLook::Unknown,
    });
    SourceSet {
        root: PathBuf::new(),
        files: sources.collect(),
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

fn settings_of(files: &[(&str, &str)], set: &SourceSet) -> (Formats, ProjectSettings) {
    let texts = files.iter();
    let texts = texts.map(|(path, text)| (PathBuf::from(path), (*text).to_owned()));
    let work = Work::new(1_000_000, None, FactSet::ALL);
    let formats = read_side(set, SideSet::HEAD, &Texts(texts.collect()), &work, 2);
    let settings = project_settings(&formats, set, SideSet::HEAD);
    (formats, settings)
}

/// The gaps of the project as paths and reasons.
pub(super) fn gaps(settings: &ProjectSettings) -> Vec<(String, Reason)> {
    let gaps = settings.gaps.iter();
    let gaps = gaps.map(|gap| (gap.path.display().to_string(), gap.reason));
    gaps.collect()
}
