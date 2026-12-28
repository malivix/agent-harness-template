//! The `LogReader` type.

use std::io::BufRead;
use std::path::PathBuf;

use super::super::answer::Reason;
use super::super::facts::{ChangeStatus, ObjectId};
use super::repository::unreadable;
use crate::git::path_of;

/// What stands at the start of each commit in the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Header {
    pub(super) id: ObjectId,
    pub(super) parents: Vec<ObjectId>,
    /// The time of the committer.
    pub(super) committed: i64,
    /// The time of the author.
    pub(super) written: i64,
    pub(super) address: Vec<u8>,
    pub(super) message: Vec<u8>,
}

/// A file in the list `--raw`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RawFile {
    pub(super) status: ChangeStatus,
    pub(super) path: PathBuf,
    pub(super) old_path: Option<PathBuf>,
}

/// Reads the output of `git log -z`. Fields end with a zero byte, and an empty field stands before
/// each commit. No path is empty and none has a zero byte, so nothing in a commit looks like the
/// start of the next one. Output that ends early or has another form is an error.
#[derive(Debug)]
pub(super) struct LogReader<R> {
    input: R,
    buffer: Vec<u8>,
}

impl<R: BufRead> LogReader<R> {
    pub(super) fn new(input: R) -> Self {
        Self {
            input,
            buffer: Vec::new(),
        }
    }

    /// The next commit, or `None` at the end.
    pub(super) fn header(&mut self) -> Result<Option<Header>, Reason> {
        if self.peek()?.is_none() {
            return Ok(None);
        }
        if !self.field()?.is_empty() {
            return Err(Reason::Unreadable);
        }
        let id = self.id()?;
        let parents = std::str::from_utf8(self.field()?).map_err(unreadable)?;
        let parents = parents.split(' ').filter(|parent| !parent.is_empty());
        let parents = parents.map(|parent| ObjectId::parse(parent).ok_or(Reason::Unreadable));
        let parents = parents.collect::<Result<_, _>>()?;
        Ok(Some(Header {
            id,
            parents,
            committed: number(self.field()?)?,
            written: number(self.field()?)?,
            address: self.field()?.to_vec(),
            message: self.field()?.to_vec(),
        }))
    }

    fn id(&mut self) -> Result<ObjectId, Reason> {
        let id = std::str::from_utf8(self.field()?).map_err(unreadable)?;
        ObjectId::parse(id).ok_or(Reason::Unreadable)
    }

    /// The files of the list `--raw`, which follows the header.
    pub(super) fn raw_files(&mut self) -> Result<Vec<RawFile>, Reason> {
        let mut files = Vec::new();
        // Only before the first one stands a line end.
        while matches!(self.peek()?, Some(b':' | b'\n')) {
            let entry = self.field()?.trim_ascii_start();
            let fields = entry.strip_prefix(b":").ok_or(Reason::Unreadable)?;
            let last = fields.rsplit(|&byte| byte == b' ').next();
            let status = status(last.and_then(|last| last.first()))?;
            let first = self.path()?;
            let has_moved = matches!(status, ChangeStatus::Renamed | ChangeStatus::Copied);
            let (path, old_path) = if has_moved {
                (self.path()?, Some(first))
            } else {
                (first, None)
            };
            files.push(RawFile {
                status,
                path,
                old_path,
            });
        }
        Ok(files)
    }

    /// The numbers of added and removed lines of `file` in the list `--numstat`. `None` for a file
    /// that is no text.
    pub(super) fn counts(&mut self, file: &RawFile) -> Result<Option<(u32, u32)>, Reason> {
        let field = self.field()?;
        let mut parts = field.splitn(3, |&byte| byte == b'\t');
        let mut part = || parts.next().ok_or(Reason::Unreadable);
        let (added, removed, path) = (part()?, part()?, part()?);
        let lines = match (added, removed) {
            (b"-", b"-") => None,
            (added, removed) => Some((number(added)?, number(removed)?)),
        };
        // A renamed file has both paths in fields of their own.
        let is_same = if let Some(old) = &file.old_path {
            path.is_empty() && self.path()? == *old && self.path()? == file.path
        } else {
            path_of(path) == file.path
        };
        if is_same {
            Ok(lines)
        } else {
            Err(Reason::Unreadable)
        }
    }

    fn path(&mut self) -> Result<PathBuf, Reason> {
        match self.field()? {
            [] => Err(Reason::Unreadable),
            path => Ok(path_of(path)),
        }
    }

    /// The next field without its zero byte.
    pub(super) fn field(&mut self) -> Result<&[u8], Reason> {
        self.until(0)?;
        self.buffer.strip_suffix(b"\0").ok_or(Reason::Unreadable)
    }

    /// The next line of a patch with its line end.
    pub(super) fn line(&mut self) -> Result<&[u8], Reason> {
        self.until(b'\n')?;
        if self.buffer.ends_with(b"\n") {
            Ok(&self.buffer)
        } else {
            Err(Reason::Unreadable)
        }
    }

    /// The next byte, which stays.
    pub(super) fn peek(&mut self) -> Result<Option<u8>, Reason> {
        Ok(self.input.fill_buf().map_err(unreadable)?.first().copied())
    }

    fn until(&mut self, end: u8) -> Result<(), Reason> {
        self.buffer.clear();
        let read = self.input.read_until(end, &mut self.buffer);
        read.map(|_| ()).map_err(unreadable)
    }
}

fn status(letter: Option<&u8>) -> Result<ChangeStatus, Reason> {
    Ok(match letter {
        Some(b'A') => ChangeStatus::Added,
        Some(b'M') => ChangeStatus::Modified,
        Some(b'D') => ChangeStatus::Deleted,
        Some(b'R') => ChangeStatus::Renamed,
        Some(b'C') => ChangeStatus::Copied,
        Some(b'T') => ChangeStatus::TypeChanged,
        _ => return Err(Reason::Unreadable),
    })
}

/// A decimal number.
pub(super) fn number<T: std::str::FromStr>(digits: &[u8]) -> Result<T, Reason> {
    let text = std::str::from_utf8(digits).map_err(unreadable)?;
    text.parse().map_err(unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Lines = Option<(u32, u32)>;

    const LOG: &[u8] = b"\x001111111111111111111111111111111111111111\0\
        2222222222222222222222222222222222222222 3333333333333333333333333333333333333333\0\
        5\x006\0a@b\0text\n\0\n\
        :100644 100644 1 2 M\0one\0\
        :100644 100644 1 2 R070\0two\0three\0\
        1\t2\tone\0\
        -\t-\t\0two\0three\0";

    /// The numbers of the times and the parents, and then the lines of each file.
    fn read(bytes: &[u8]) -> Result<([i64; 3], Vec<Lines>), Reason> {
        let mut log = LogReader::new(bytes);
        let header = log.header()?.ok_or(Reason::Unreadable)?;
        let parents = header.parents.len().try_into().unwrap();
        let numbers = [parents, header.committed, header.written];
        let files = log.raw_files()?;
        let counts: Result<Vec<_>, Reason> = files.iter().map(|it| log.counts(it)).collect();
        if files.len() == 2 && log.header()?.is_none() {
            Ok((numbers, counts?))
        } else {
            Err(Reason::Unreadable)
        }
    }

    #[test]
    fn output_that_ends_early_is_an_error() {
        assert_eq!(read(LOG), Ok(([2, 5, 6], vec![Some((1, 2)), None])));
        for length in 0..LOG.len() {
            assert_eq!(read(&LOG[..length]), Err(Reason::Unreadable), "{length}");
        }
    }

    #[test]
    fn numbers_of_another_file_are_an_error() {
        let text = String::from_utf8_lossy(LOG);
        for (right, wrong) in [
            ("2\tone", "2\ttwo"),
            ("\t\0two", "\t\0one"),
            ("three\x001", "four\x001"),
            ("M\0", "X\0"),
            ("M\0one", "M\0"),
            ("1\t2", "x\t2"),
        ] {
            let changed = text.replacen(right, wrong, 1);
            assert_ne!(changed, text, "{right}");
            assert_eq!(read(changed.as_bytes()), Err(Reason::Unreadable), "{wrong}");
        }
    }
}
