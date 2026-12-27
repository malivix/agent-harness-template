//! What the change touches, and what of it was there before.

use std::collections::HashMap;
use std::hash::Hash;
use std::path::Path;
use std::sync::Arc;

use super::View;
use crate::engine::Project;
use crate::engine::answer::BaseMatch;
use crate::engine::facts::{ChangeStatus, ChangedFile, FileRecord, SideSet, SourceFile, SourceSet};

/// True for a version that the change made or replaced. The others hold nothing new.
pub(crate) fn is_changed(file: &SourceFile) -> bool {
    let bases = (0..4).fold(SideSet::default(), |all, at| all.with(SideSet::base(at)));
    !(file.side.has(SideSet::HEAD) && file.side.has(bases))
}

/// The records of the changed files of one side. One that a tool wrote or that comes from
/// elsewhere has no finding, so what it had at a base must not pay for one either.
pub(super) fn changed<'a>(
    view: &View<'a>,
    side: &'a Project,
) -> impl Iterator<Item = (&'a SourceFile, &'a FileRecord)> {
    let set = view.sources();
    let records = side.records().iter();
    let files = records.filter_map(|record| Some((set.file(record.file)?, &**record)));
    files.filter(|(file, _)| is_changed(file) && file.class.may_get_finding())
}

/// What the change did to the file with this path.
pub(super) fn change_of<'a>(set: &'a SourceSet, path: &Path) -> Option<&'a ChangedFile> {
    let files = &set.change.files;
    let at = files.binary_search_by(|own| (*own.path).cmp(path)).ok()?;
    files.get(at)
}

/// The old and the new path of each file that moved. The source of a copy still stands at its own
/// place, so a copy is a new file.
pub(super) fn moves(set: &SourceSet) -> impl Iterator<Item = (&Path, &Arc<Path>)> {
    let files = set.change.files.iter();
    let moved = files.filter(|file| file.status != ChangeStatus::Copied);
    moved.filter_map(|file| Some((file.old_path.as_deref()?, &file.path)))
}

/// How often each thing stood in the changed files of a merge base. What moved between them is
/// not new.
#[derive(Debug)]
pub(super) struct Pool<K>(HashMap<K, u32>);

impl<K: Eq + Hash> Pool<K> {
    pub(super) fn new() -> Self {
        Self(HashMap::new())
    }

    pub(super) fn add(&mut self, key: K) {
        *self.0.entry(key).or_default() += 1;
    }

    /// Takes one of them out.
    pub(super) fn take(&mut self, key: &K) -> BaseMatch {
        match self.0.get_mut(key).filter(|left| **left > 0) {
            Some(left) => {
                *left -= 1;
                BaseMatch::There
            }
            None => BaseMatch::NotThere,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::engine::facts::Change;

    #[test]
    fn a_renamed_file_moved_and_a_copy_is_new() {
        let file = |path: &str, status| ChangedFile {
            path: Arc::from(Path::new(path)),
            old_path: Some(Arc::from(Path::new("old.py"))),
            status,
            added: Vec::new(),
            removed: Vec::new(),
        };
        let set = SourceSet {
            root: PathBuf::new(),
            files: Vec::new(),
            gaps: Vec::new(),
            modules: Vec::new(),
            change: Change {
                head: None,
                bases: Ok(Vec::new()),
                files: vec![
                    file("copy.py", ChangeStatus::Copied),
                    file("new.py", ChangeStatus::Renamed),
                ],
                commits: Vec::new(),
            },
        };
        let moved: Vec<_> = moves(&set).map(|(old, now)| (old, &**now)).collect();
        assert_eq!(moved, [(Path::new("old.py"), Path::new("new.py"))]);
    }
}
