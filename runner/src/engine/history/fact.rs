//! The `Fact` trait.

use std::io::BufRead;

use super::super::answer::Reason;
use super::super::facts::ObjectId;
use super::log_reader::{Header, LogReader};
use super::{CommitFacts, CommitLines};
use crate::store::codec::{CodecFault, commit_lines, commits};
use crate::store::{Kind, StoredRows};

/// Something about a commit that the log tells and the store keeps.
pub(super) trait Fact: Sized + Send + PartialEq {
    /// Where it is stored.
    const KIND: Kind;
    /// The options of the log that show it.
    const OPTIONS: &'static [&'static str];

    fn id(&self) -> ObjectId;
    /// The steps that it costs whoever receives it.
    fn steps(&self) -> u64;
    /// Reads what stands after the header of its commit.
    fn read(header: &Header, log: &mut LogReader<impl BufRead>) -> Result<Self, Reason>;
    fn encode(&self) -> Result<Vec<u8>, CodecFault>;
    fn decode(id: ObjectId, row: &[u8]) -> Result<Self, CodecFault>;

    /// The stored fact, or `None` when there is none that can be read.
    fn stored(rows: &StoredRows, id: ObjectId) -> Option<Self> {
        let row = rows.get(&crate::store::Key::of_commit(&id))?;
        Self::decode(id, row).ok()
    }
}

impl Fact for CommitFacts {
    const KIND: Kind = Kind::Commits;
    const OPTIONS: &'static [&'static str] = &["-M50%", "--numstat"];

    fn id(&self) -> ObjectId {
        self.id
    }

    fn steps(&self) -> u64 {
        1 + self.files.len() as u64
    }

    fn read(header: &Header, log: &mut LogReader<impl BufRead>) -> Result<Self, Reason> {
        super::commit_reader::commit(header, log)
    }

    fn encode(&self) -> Result<Vec<u8>, CodecFault> {
        commits::encode(self)
    }

    fn decode(id: ObjectId, row: &[u8]) -> Result<Self, CodecFault> {
        commits::decode(id, row)
    }
}

impl Fact for CommitLines {
    const KIND: Kind = Kind::CommitLines;
    const OPTIONS: &'static [&'static str] = &["-M50%", "-p"];

    fn id(&self) -> ObjectId {
        self.id
    }

    fn steps(&self) -> u64 {
        let lines = |file: &super::FileLines| file.added.len() + file.removed.len();
        1 + self.files.iter().map(lines).sum::<usize>() as u64
    }

    fn read(header: &Header, log: &mut LogReader<impl BufRead>) -> Result<Self, Reason> {
        super::line_reader::lines(header, log)
    }

    fn encode(&self) -> Result<Vec<u8>, CodecFault> {
        commit_lines::encode(self)
    }

    fn decode(id: ObjectId, row: &[u8]) -> Result<Self, CodecFault> {
        commit_lines::decode(id, row)
    }
}
