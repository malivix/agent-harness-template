//! The row of the changed lines of a commit: the number of files, and for each file the hashes of
//! the added and of the removed lines, each list with its length first.

use super::{ByteReader, ByteWriter, CodecFault};
use crate::engine::facts::ObjectId;
use crate::engine::{CommitLines, FileLines};

/// The bytes of the lines, without the ID of the commit, which is the key.
///
/// # Errors
///
/// [`CodecFault::TooLong`].
pub fn encode(lines: &CommitLines) -> Result<Vec<u8>, CodecFault> {
    let mut row = ByteWriter::default();
    row.count(lines.files.len())?;
    for file in &lines.files {
        for hashes in [&file.added, &file.removed] {
            row.count(hashes.len())?;
            for &hash in hashes {
                row.u64(hash);
            }
        }
    }
    Ok(row.into_bytes())
}

/// The lines of the commit `id` from their bytes.
///
/// # Errors
///
/// [`CodecFault::Damaged`].
pub fn decode(id: ObjectId, row: &[u8]) -> Result<CommitLines, CodecFault> {
    let mut row = ByteReader::new(row);
    let count = row.count(4 + 4)?;
    let mut files = Vec::with_capacity(count);
    for _ in 0..count {
        files.push(FileLines {
            added: hashes(&mut row)?,
            removed: hashes(&mut row)?,
        });
    }
    row.end()?;
    Ok(CommitLines { id, files })
}

fn hashes(row: &mut ByteReader<'_>) -> Result<Vec<u64>, CodecFault> {
    let count = row.count(8)?;
    let mut hashes = Vec::with_capacity(count);
    for _ in 0..count {
        hashes.push(row.u64()?);
    }
    Ok(hashes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CommitLines {
        let file = |added: &[u64], removed: &[u64]| FileLines {
            added: added.to_vec(),
            removed: removed.to_vec(),
        };
        CommitLines {
            id: ObjectId::from_bytes(&[1; 32]).unwrap(),
            files: vec![file(&[1, u64::MAX], &[]), file(&[], &[]), file(&[3], &[4])],
        }
    }

    #[test]
    fn lines_come_back_and_their_bytes_stay_the_same() {
        let lines = sample();
        let row = encode(&lines).unwrap();
        let hash = crate::sha256::hex(&row);
        assert_eq!((row.len(), &hash[..16]), (60, "88ef2636346da55d"));
        assert_eq!(decode(lines.id, &row), Ok(lines));
    }

    #[test]
    fn every_cut_is_damage_and_no_changed_byte_makes_a_panic() {
        let lines = sample();
        let row = encode(&lines).unwrap();
        for length in 0..row.len() {
            assert_eq!(decode(lines.id, &row[..length]), Err(CodecFault::Damaged));
            for mask in 1..=u8::MAX {
                let mut changed = row.clone();
                changed[length] ^= mask;
                assert_ne!(decode(lines.id, &changed).as_ref(), Ok(&lines));
            }
        }
        let longer = [&row[..], &[0]].concat();
        assert_eq!(decode(lines.id, &longer), Err(CodecFault::Damaged));
    }
}
