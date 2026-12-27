//! What Git lists: today's files, and the files that differ from a commit.

use std::path::Path;
use std::sync::Arc;

use super::call::fault;
use crate::engine::facts::{ChangeStatus, ObjectId};
use crate::exit::HarnessError;
use crate::git::path_of;

/// Today's files: those that Git tracks and those that it would add, in one start.
pub(super) const FILES: &[&str] = &["ls-files", "-v", "-s", "-o", "--exclude-standard", "-z"];

/// The tracked files whose text Git converts before it compares them: by a filter, by `ident` or
/// from another encoding. What Git says of them is not about the bytes on the disk.
pub(super) const CONVERTED: &[&str] = &[
    "ls-files",
    "-z",
    "--",
    ":(exclude,attr:!filter !ident !working-tree-encoding)",
];

/// The files that differ from the commit that follows. Each flag that a setting of the user
/// could change is named.
pub(super) const CHANGES: &[&str] = &[
    "diff",
    "--raw",
    "--no-abbrev",
    "-z",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--relative",
    "--ignore-submodules=none",
    "-O/dev/null",
    "-l1000",
];

/// The mode of another repository inside this one.
const MODULE: &[u8] = b"160000";

/// The mode of a link.
const LINK: &[u8] = b"120000";

/// What Git says about the edits of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Word {
    /// Each edit.
    Good,
    /// Nothing: it was told not to look.
    Hidden,
    /// It compares another text than the one on the disk, see [`CONVERTED`].
    Converted,
}

/// A file of today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Listed {
    pub(super) path: Arc<Path>,
    /// What Git holds of it. `None` for a file that Git does not track.
    pub(super) id: Option<ObjectId>,
    /// What the word of Git about its edits is worth.
    pub(super) word: Word,
    /// Git holds it as a link, so its object is a path and no text.
    pub(super) link: bool,
}

impl Listed {
    /// A file that Git does not hold.
    pub(super) fn untracked(path: Arc<Path>) -> Self {
        Self {
            path,
            id: None,
            word: Word::Good,
            link: false,
        }
    }
}

/// The answer to [`FILES`].
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct FileList {
    /// Sorted by path.
    pub(super) files: Vec<Listed>,
    /// Other repositories that Git tracks as one entry. Nobody reads their files here.
    pub(super) modules: Vec<Arc<Path>>,
    /// Those of them about whose edits Git was told to say nothing.
    pub(super) hidden_modules: Vec<Arc<Path>>,
    /// Folders with a `.git` of their own that Git does not track.
    pub(super) nested: Vec<Arc<Path>>,
}

/// A file that differs from a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Difference {
    /// Its path now, or the one that it had when it is gone.
    pub(super) path: Arc<Path>,
    /// The path that it had, when that was another one.
    pub(super) old_path: Option<Arc<Path>>,
    /// The old bytes. `None` when there was no regular file.
    pub(super) old: Option<ObjectId>,
    pub(super) status: ChangeStatus,
}

/// Reads the answer to [`FILES`].
pub(super) fn files(answer: &[u8]) -> Result<FileList, HarnessError> {
    let mut list = FileList::default();
    for record in records(answer)? {
        let unknown = || fault("git ls-files gave a line that is not known");
        let (tag, rest) = record.split_first_chunk::<2>().ok_or_else(unknown)?;
        if tag == b"? " {
            if let Some(folder) = rest.strip_suffix(b"/") {
                list.nested.push(path(folder));
            } else {
                list.files.push(Listed::untracked(path(rest)));
            }
            continue;
        }
        let tab = rest.iter().position(|byte| *byte == b'\t');
        let (facts, name) = rest.split_at(tab.ok_or_else(unknown)?);
        let mut words = facts.split(|byte| *byte == b' ');
        let (Some(mode), Some(id)) = (words.next(), words.next().and_then(object)) else {
            return Err(unknown());
        };
        let path = path(&name[1..]);
        let is_hidden = tag[0] == b'S' || tag[0].is_ascii_lowercase();
        if mode == MODULE {
            if is_hidden {
                list.hidden_modules.push(Arc::clone(&path));
            }
            list.modules.push(path);
        } else {
            list.files.push(Listed {
                path,
                id: Some(id),
                word: if is_hidden { Word::Hidden } else { Word::Good },
                link: mode == LINK,
            });
        }
    }
    // An unmerged file has a line for each of its versions.
    list.files.sort_by(|a, b| a.path.cmp(&b.path));
    list.files.dedup_by(|a, b| a.path == b.path);
    list.modules.dedup();
    Ok(list)
}

/// Marks the files that stand in the answer to [`CONVERTED`].
pub(super) fn mark_converted(files: &mut [Listed], answer: &[u8]) -> Result<(), HarnessError> {
    for name in records(answer)? {
        let path = path_of(name);
        if let Ok(place) = files.binary_search_by(|file| (*file.path).cmp(&path)) {
            let file = &mut files[place];
            // A hidden one is not compared, so nothing is converted.
            if file.word == Word::Good {
                file.word = Word::Converted;
            }
        }
    }
    Ok(())
}

/// Reads the answer to [`CHANGES`].
pub(super) fn changes(answer: &[u8]) -> Result<Vec<Difference>, HarnessError> {
    let unknown = || fault("git diff gave a line that is not known");
    let mut records = records(answer)?.into_iter();
    let mut found = Vec::new();
    while let Some(facts) = records.next() {
        let facts = facts.strip_prefix(b":").ok_or_else(unknown)?;
        let words: Vec<&[u8]> = facts.split(|byte| *byte == b' ').collect();
        let [old_mode, new_mode, old, _, letters] = words[..] else {
            return Err(unknown());
        };
        let letter = *letters.first().ok_or_else(unknown)?;
        let first = path(records.next().ok_or_else(unknown)?);
        let (path, old_path) = if matches!(letter, b'R' | b'C') {
            (path(records.next().ok_or_else(unknown)?), Some(first))
        } else {
            (first, None)
        };
        let is_file = |mode: &[u8]| mode.starts_with(b"100");
        let is_none = |mode: &[u8]| mode == MODULE || mode == b"000000";
        if is_none(old_mode) && is_none(new_mode) {
            continue;
        }
        let old = if is_file(old_mode) {
            Some(object(old).ok_or_else(unknown)?)
        } else {
            None
        };
        let status = match letter {
            _ if is_none(old_mode) => ChangeStatus::Added,
            _ if is_none(new_mode) && letter != b'U' => ChangeStatus::Deleted,
            b'R' => ChangeStatus::Renamed,
            b'C' => ChangeStatus::Copied,
            b'T' => ChangeStatus::TypeChanged,
            _ => ChangeStatus::Modified,
        };
        found.push(Difference {
            path,
            old_path,
            old,
            status,
        });
    }
    Ok(found)
}

/// The submodules in the answer to [`CHANGES`]: those with another commit, with edits, or that are new.
pub(super) fn changed_modules(answer: &[u8]) -> Result<Vec<Arc<Path>>, HarnessError> {
    let mut records = records(answer)?.into_iter();
    let mut found = Vec::new();
    while let Some(facts) = records.next() {
        let mut words = facts.trim_prefix(b":").split(|byte| *byte == b' ');
        let has_module = words.by_ref().take(2).any(|mode| mode == MODULE);
        let is_moved = words
            .next_back()
            .is_some_and(|word| matches!(word.first(), Some(b'R' | b'C')));
        let paths = records.by_ref().take(if is_moved { 2 } else { 1 });
        let paths: Vec<&[u8]> = paths.collect();
        if has_module {
            found.extend(paths.into_iter().map(path));
        }
    }
    Ok(found)
}

/// The parts of an answer, each closed by a zero byte. An answer without the last one is cut.
fn records(answer: &[u8]) -> Result<Vec<&[u8]>, HarnessError> {
    let Some((last, all)) = answer.split_last() else {
        return Ok(Vec::new());
    };
    if *last != 0 {
        return Err(fault("the answer of Git is cut"));
    }
    Ok(all.split(|byte| *byte == 0).collect())
}

fn path(bytes: &[u8]) -> Arc<Path> {
    Arc::from(path_of(bytes))
}

fn object(hex: &[u8]) -> Option<ObjectId> {
    ObjectId::parse(std::str::from_utf8(hex).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789012345678901234567890123456789";
    const NONE: &str = "0000000000000000000000000000000000000000";

    #[test]
    fn each_tag_of_the_list_is_understood() {
        let text = format!(
            "? new.rs\0? other/\0M 100644 {ID} 1\tm.rs\0M 100644 {ID} 2\tm.rs\0H 100644 {ID} 0\ta b\t.rs\0\
             h 100644 {ID} 0\tquiet.rs\0S 100644 {ID} 0\tsparse.rs\0H 160000 {ID} 0\tmodule\0"
        );
        let list = files(text.as_bytes()).unwrap();
        let seen: Vec<(&str, bool, bool)> = list
            .files
            .iter()
            .map(|file| {
                (
                    file.path.to_str().unwrap(),
                    file.id.is_some(),
                    file.word == Word::Hidden,
                )
            })
            .collect();
        let expected = [
            ("a b\t.rs", true, false),
            ("m.rs", true, false),
            ("new.rs", false, false),
            ("quiet.rs", true, true),
            ("sparse.rs", true, true),
        ];
        assert_eq!(seen, expected);
        assert_eq!(list.modules, [Arc::from(Path::new("module"))]);
        assert_eq!(list.nested, [Arc::from(Path::new("other"))]);
    }

    #[test]
    fn a_cut_or_unknown_answer_is_an_error() {
        for text in ["H", "H 100644\0", "H 100644 12 0\ta\0", "? a"] {
            files(text.as_bytes()).unwrap_err();
        }
        for text in [
            format!(":100644 100644 {ID} {NONE} M\0"),
            format!("100644 100644 {ID} {NONE} M\0a\0"),
            format!(":100644 100644 {ID} {NONE} R100\0a\0"),
            format!(":100644 100644 12 {NONE} M\0a\0"),
        ] {
            changes(text.as_bytes()).unwrap_err();
        }
        assert_eq!(files(b"").unwrap(), FileList::default());
        assert_eq!(changes(b"").unwrap(), []);
    }

    #[test]
    fn each_status_of_the_diff_is_understood() {
        let text = format!(
            ":100644 100644 {ID} {NONE} M\0m\0:000000 100644 {NONE} {ID} A\0a\0\
             :100644 000000 {ID} {NONE} D\0d\0:100644 100644 {ID} {ID} R090\0old\0new\0\
             :120000 100644 {ID} {NONE} T\0t\0:160000 160000 {ID} {NONE} M\0module\0\
             :160000 100644 {ID} {NONE} T\0was-module\0:100644 000000 {ID} {NONE} U\0u\0"
        );
        let found = changes(text.as_bytes()).unwrap();
        let seen: Vec<(&str, ChangeStatus, bool)> = found
            .iter()
            .map(|one| (one.path.to_str().unwrap(), one.status, one.old.is_some()))
            .collect();
        let expected = [
            ("m", ChangeStatus::Modified, true),
            ("a", ChangeStatus::Added, false),
            ("d", ChangeStatus::Deleted, true),
            ("new", ChangeStatus::Renamed, true),
            ("t", ChangeStatus::TypeChanged, false),
            ("was-module", ChangeStatus::Added, false),
            ("u", ChangeStatus::Modified, true),
        ];
        assert_eq!(seen, expected);
        assert_eq!(found[3].old_path.as_deref(), Some(Path::new("old")));
        let modules = changed_modules(text.as_bytes()).unwrap();
        let modules: Vec<_> = modules.iter().map(|path| path.to_str().unwrap()).collect();
        assert_eq!(modules, ["module", "was-module"]);
    }
}
