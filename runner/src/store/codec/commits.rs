//! The row of a commit.
//!
//! | Size | Field |
//! | --- | --- |
//! | 1 | number of parents |
//! | 8 | time of the author |
//! | 8 | author |
//! | 1 | 1 for a fix, 2 for a revert, 4 for a merge, 0 for any other |
//! | 32 | ID of the reverted commit, or zeros |
//! | 4 | number of files, and then for each |
//! | 1 | status |
//! | 4, 4 | added and deleted lines, or twice `u32::MAX` when they are not known |
//! | 2 + n | path |
//! | 2 + n | path before, empty when it is the same |

use std::path::{Path, PathBuf};

use super::{ByteReader, ByteWriter, CodecFault};
use crate::engine::facts::{ChangeStatus, ObjectId};
use crate::engine::{CommitFacts, CommitKind, FileChange};

/// In place of a number of lines that is not known.
const NO_LINES: u32 = u32::MAX;
/// The fewest bytes of a file.
const LEAST: usize = 1 + 4 + 4 + 2 + 2;

const KINDS: [(CommitKind, u8); 4] = [
    (CommitKind::Other, 0),
    (CommitKind::Fix, 1),
    (CommitKind::Revert, 2),
    (CommitKind::Merge, 4),
];

const STATUS: [(ChangeStatus, u8); 6] = [
    (ChangeStatus::Added, b'A'),
    (ChangeStatus::Modified, b'M'),
    (ChangeStatus::Deleted, b'D'),
    (ChangeStatus::Renamed, b'R'),
    (ChangeStatus::Copied, b'C'),
    (ChangeStatus::TypeChanged, b'T'),
];

/// The bytes of a commit, without its ID, which is the key.
///
/// # Errors
///
/// [`CodecFault::TooLong`].
pub fn encode(commit: &CommitFacts) -> Result<Vec<u8>, CodecFault> {
    let mut row = ByteWriter::default();
    row.u8(commit.parents);
    row.i64(commit.time);
    row.fixed(&commit.author);
    row.u8(byte_of(&KINDS, &commit.kind)?);
    let reverts = commit.reverts.map_or([0; 32], |id| id.padded());
    row.fixed(&reverts);
    row.count(commit.files.len())?;
    for file in &commit.files {
        row.u8(byte_of(&STATUS, &file.status)?);
        let (added, deleted) = match file.lines {
            Some((NO_LINES, _) | (_, NO_LINES)) => return Err(CodecFault::TooLong),
            Some(lines) => lines,
            None => (NO_LINES, NO_LINES),
        };
        row.u32(added);
        row.u32(deleted);
        row.short_text(bytes_of(&file.path))?;
        let old = file.old_path.as_deref().unwrap_or(Path::new(""));
        row.short_text(bytes_of(old))?;
    }
    Ok(row.into_bytes())
}

/// The commit `id` from its bytes.
///
/// # Errors
///
/// [`CodecFault::Damaged`].
pub fn decode(id: ObjectId, row: &[u8]) -> Result<CommitFacts, CodecFault> {
    let mut row = ByteReader::new(row);
    let parents = row.u8()?;
    let time = row.i64()?;
    let author = row.fixed()?;
    let kind = value_of(&KINDS, row.u8()?)?;
    let reverts = reverted(&id, &row.fixed()?)?;
    let count = row.count(LEAST)?;
    let mut files: Vec<FileChange> = Vec::with_capacity(count);
    for _ in 0..count {
        let file = file(&mut row)?;
        if files.last().is_some_and(|last| last.path >= file.path) {
            return Err(CodecFault::Damaged);
        }
        files.push(file);
    }
    row.end()?;
    Ok(CommitFacts {
        id,
        parents,
        time,
        author,
        kind,
        reverts,
        files,
    })
}

/// All IDs of a repository have one length.
fn reverted(id: &ObjectId, padded: &[u8; 32]) -> Result<Option<ObjectId>, CodecFault> {
    if *padded == [0; 32] {
        return Ok(None);
    }
    let (own, zeros) = padded.split_at(id.as_bytes().len());
    if zeros.iter().any(|&byte| byte != 0) {
        return Err(CodecFault::Damaged);
    }
    ObjectId::from_bytes(own)
        .map(Some)
        .ok_or(CodecFault::Damaged)
}

fn file(row: &mut ByteReader<'_>) -> Result<FileChange, CodecFault> {
    let status = value_of(&STATUS, row.u8()?)?;
    let lines = match (row.u32()?, row.u32()?) {
        (NO_LINES, NO_LINES) => None,
        (NO_LINES, _) | (_, NO_LINES) => return Err(CodecFault::Damaged),
        lines => Some(lines),
    };
    let (path, old) = (row.short_text()?, row.short_text()?);
    let has_moved = matches!(status, ChangeStatus::Renamed | ChangeStatus::Copied);
    if path.is_empty() || has_moved == old.is_empty() {
        return Err(CodecFault::Damaged);
    }
    Ok(FileChange {
        status,
        lines,
        path: path_of(path),
        old_path: has_moved.then(|| path_of(old)),
    })
}

fn byte_of<T: PartialEq>(all: &[(T, u8)], value: &T) -> Result<u8, CodecFault> {
    let found = all.iter().find(|(known, _)| known == value);
    found.map(|(_, byte)| *byte).ok_or(CodecFault::Damaged)
}

fn value_of<T: Copy>(all: &[(T, u8)], byte: u8) -> Result<T, CodecFault> {
    let found = all.iter().find(|(_, known)| *known == byte);
    found.map(|(value, _)| *value).ok_or(CodecFault::Damaged)
}

/// On Unix a path can be any bytes.
#[cfg(unix)]
fn bytes_of(path: &Path) -> &[u8] {
    use std::os::unix::ffi::OsStrExt as _;
    path.as_os_str().as_bytes()
}

/// Git gives text. Anything else becomes an empty path, which the reader refuses.
#[cfg(not(unix))]
fn bytes_of(path: &Path) -> &[u8] {
    path.to_str().unwrap_or_default().as_bytes()
}

#[cfg(unix)]
fn path_of(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn path_of(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(byte: u8) -> ObjectId {
        ObjectId::from_bytes(&[byte; 20]).unwrap()
    }

    fn sample() -> CommitFacts {
        let file = |status, path: &str, lines, old: Option<&str>| FileChange {
            status,
            lines,
            path: path.into(),
            old_path: old.map(PathBuf::from),
        };
        CommitFacts {
            id: id(1),
            parents: 1,
            time: -5,
            author: *b"abcdefgh",
            kind: CommitKind::Fix,
            reverts: Some(id(7)),
            files: vec![
                file(ChangeStatus::Modified, "a/b.rs", Some((3, 0)), None),
                file(ChangeStatus::Added, "a.rs", None, None),
                file(ChangeStatus::Renamed, "ü.rs", Some((0, 0)), Some("u.rs")),
            ],
        }
    }

    #[test]
    fn a_commit_comes_back() {
        let commit = sample();
        let row = encode(&commit).unwrap();
        assert_eq!(decode(commit.id, &row), Ok(commit));
    }

    /// Whoever changes the bytes must raise the version of the kind.
    #[test]
    fn the_bytes_stay_the_same() {
        let row = encode(&sample()).unwrap();
        let hash = crate::sha256::hex(&row);
        assert_eq!((row.len(), &hash[..16]), (112, "e1f74beae5f600b5"));
    }

    #[test]
    fn every_cut_is_damage_and_no_changed_byte_makes_a_panic() {
        let commit = sample();
        let row = encode(&commit).unwrap();
        for length in 0..row.len() {
            assert_eq!(decode(commit.id, &row[..length]), Err(CodecFault::Damaged));
            for mask in 1..=u8::MAX {
                let mut changed = row.clone();
                changed[length] ^= mask;
                // What still reads is another commit, never the same one.
                assert_ne!(decode(commit.id, &changed).as_ref(), Ok(&commit));
            }
        }
        let longer = [&row[..], &[0]].concat();
        assert_eq!(decode(commit.id, &longer), Err(CodecFault::Damaged));
    }

    #[test]
    fn what_cannot_be_is_damage_and_what_does_not_fit_is_refused() {
        let damaged = |change: fn(&mut CommitFacts)| {
            let mut commit = sample();
            change(&mut commit);
            decode(commit.id, &encode(&commit).unwrap())
        };
        assert_eq!(damaged(|it| it.files.reverse()), Err(CodecFault::Damaged));
        assert_eq!(
            damaged(|it| it.files[2].old_path = None),
            Err(CodecFault::Damaged)
        );
        assert_eq!(
            damaged(|it| it.files[0].path = "".into()),
            Err(CodecFault::Damaged)
        );
        let long = |it: &mut CommitFacts| it.reverts = ObjectId::from_bytes(&[9; 32]);
        assert_eq!(damaged(long), Err(CodecFault::Damaged));
        let mut commit = sample();
        commit.files[0].path = "x".repeat(65_536).into();
        assert_eq!(encode(&commit), Err(CodecFault::TooLong));
        commit.files[0].path = "x".into();
        commit.files[0].lines = Some((u32::MAX, 0));
        assert_eq!(encode(&commit), Err(CodecFault::TooLong));
    }
}
