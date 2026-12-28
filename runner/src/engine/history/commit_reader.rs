//! Reads the facts of a commit from the log.

use std::io::BufRead;

use super::super::answer::Reason;
use super::log_reader::{Header, LogReader};
use super::{CommitFacts, FileChange, title};

/// The commit with the list `--raw` and the numbers of `--numstat`, which has the same order.
pub(super) fn commit(
    header: &Header,
    log: &mut LogReader<impl BufRead>,
) -> Result<CommitFacts, Reason> {
    let raw = log.raw_files()?;
    let mut lines = Vec::with_capacity(raw.len());
    for file in &raw {
        lines.push(log.counts(file)?);
    }
    let files = raw.into_iter().zip(lines).map(|(file, lines)| FileChange {
        status: file.status,
        lines,
        path: file.path,
        old_path: file.old_path,
    });
    Ok(facts(header, files.collect()))
}

/// The same in a partial clone, where nobody can count the lines.
pub(super) fn names(
    header: &Header,
    log: &mut LogReader<impl BufRead>,
) -> Result<CommitFacts, Reason> {
    let files = log.raw_files()?.into_iter().map(|file| FileChange {
        status: file.status,
        lines: None,
        path: file.path,
        old_path: file.old_path,
    });
    Ok(facts(header, files.collect()))
}

fn facts(header: &Header, mut files: Vec<FileChange>) -> CommitFacts {
    files.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    let hash = crate::sha256::digest(&header.address);
    let mut author = [0; 8];
    author.copy_from_slice(&hash[..8]);
    CommitFacts {
        id: header.id,
        parents: header.parents.clone(),
        time: header.written,
        author,
        kind: title::kind(header.parents.len(), &header.message),
        reverts: title::reverted(&header.message, &header.id),
        files,
    }
}
