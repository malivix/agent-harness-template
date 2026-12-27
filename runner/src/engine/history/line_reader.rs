//! Reads the changed lines of a commit from a patch.

use std::io::BufRead;

use super::super::answer::Reason;
use super::super::facts::ChangeStatus;
use super::log_reader::{Header, LogReader, RawFile, number};
use super::{CommitLines, FileLines};

/// The lines of all files in the order of their paths. The patch has the order of the list
/// `--raw`, so no path is read from it.
pub(super) fn lines(
    header: &Header,
    log: &mut LogReader<impl BufRead>,
) -> Result<CommitLines, Reason> {
    let raw = log.raw_files()?;
    let mut files = Vec::with_capacity(raw.len());
    if !raw.is_empty() {
        // An empty field stands between the list and the patch.
        if !log.field()?.is_empty() {
            return Err(Reason::Unreadable);
        }
        patch(&raw, log, &mut files)?;
    }
    let mut pairs: Vec<(RawFile, FileLines)> = raw.into_iter().zip(files).collect();
    pairs.sort_unstable_by(|(left, _), (right, _)| left.path.cmp(&right.path));
    Ok(CommitLines {
        id: header.id,
        files: pairs.into_iter().map(|(_, lines)| lines).collect(),
    })
}

fn patch(
    raw: &[RawFile],
    log: &mut LogReader<impl BufRead>,
    files: &mut Vec<FileLines>,
) -> Result<(), Reason> {
    // Parts of the last file that are still to come.
    let mut parts = 0;
    let mut is_binary = false;
    // A zero byte stands before the next commit. Lines with one are read as part of a hunk.
    while !matches!(log.peek()?, None | Some(0)) {
        let line = log.line()?;
        if line.starts_with(b"diff --git ") {
            if parts == 0 {
                let file = raw.get(files.len()).ok_or(Reason::Unreadable)?;
                files.push(FileLines::default());
                is_binary = false;
                // A file that becomes a link is shown as deleted and then as new.
                parts = if file.status == ChangeStatus::TypeChanged {
                    2
                } else {
                    1
                };
            }
            parts -= 1;
        } else if let Some(sizes) = line.strip_prefix(b"@@ -") {
            let (removed, added) = hunk_sizes(sizes)?;
            let file = files.last_mut().ok_or(Reason::Unreadable)?;
            hunk(removed, added, log, file)?;
            if is_binary {
                *file = FileLines::default();
            }
        } else if line.starts_with(b"Binary files ") {
            // Git counts no line of a link that became such a file, or the reverse, and shows it.
            *files.last_mut().ok_or(Reason::Unreadable)? = FileLines::default();
            is_binary = true;
        }
    }
    if files.len() == raw.len() && parts == 0 {
        Ok(())
    } else {
        Err(Reason::Unreadable)
    }
}

/// The two numbers of lines in `12,3 +14 @@`, with those around the change. A missing one is 1.
fn hunk_sizes(text: &[u8]) -> Result<(u64, u64), Reason> {
    let mut words = text.split(|&byte| byte == b' ');
    let old = words.next().ok_or(Reason::Unreadable)?;
    let new = words.next().and_then(|word| word.strip_prefix(b"+"));
    let size = |word: &[u8]| match word.iter().position(|&byte| byte == b',') {
        Some(at) => number(&word[at + 1..]),
        None => Ok(1),
    };
    Ok((size(old)?, size(new.ok_or(Reason::Unreadable)?)?))
}

fn hunk(
    mut removed: u64,
    mut added: u64,
    log: &mut LogReader<impl BufRead>,
    file: &mut FileLines,
) -> Result<(), Reason> {
    while removed > 0 || added > 0 {
        match log.line()?.split_first() {
            Some((b' ', _)) if removed > 0 && added > 0 => {
                removed -= 1;
                added -= 1;
            }
            Some((b'-', line)) if removed > 0 => {
                removed -= 1;
                file.removed.push(FileLines::hash(line));
            }
            Some((b'+', line)) if added > 0 => {
                added -= 1;
                file.added.push(FileLines::hash(line));
            }
            // "\ No newline at end of file" stands after the line that it is about.
            Some((b'\\', _)) => {}
            _ => return Err(Reason::Unreadable),
        }
    }
    Ok(())
}
