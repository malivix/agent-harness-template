//! The form of a table in bytes. Numbers are little endian.
//!
//! | Offset | Size | Field |
//! | --- | --- | --- |
//! | 0 | 8 | `HRNSTOR1` |
//! | 8 | 4 | kind |
//! | 12 | 4 | version of the kind |
//! | 16 | 8 | length of the file |
//! | 24 | 4 | n, the number of rows |
//! | 28 | 4 | 0 |
//! | 32 | 32 | context |
//! | 64 | 32 n | keys, strictly rising |
//! | 64 + 32 n | 8 (n + 1) | start of each row, then the end of the last |
//! | 72 + 40 n | | rows |
//! | length - 32 | 32 | seal: the SHA-256 of all bytes before it |

use std::ops::Range;

use super::super::folder::{disk::TABLE, hex};
use super::super::{Context, Key, Kind, StoredTable};

const MAGIC: [u8; 8] = *b"HRNSTOR1";
const HEAD: usize = 64;
const KEY: usize = 32;
const PLACE: usize = 8;
const SEAL: usize = 32;

/// The bytes of a table without a row.
pub(in crate::store) const EMPTY: usize = HEAD + PLACE + SEAL;
/// What a row takes besides its value.
pub(in crate::store) const PER_ROW: usize = KEY + PLACE;

/// What the rows of a table are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::store) struct Head {
    kind: u32,
    version: u32,
    pub(in crate::store) context: Context,
}

impl Head {
    pub(in crate::store) fn new(kind: Kind, context: &Context) -> Self {
        Self {
            kind: kind.number(),
            version: kind.version(),
            context: *context,
        }
    }
}

/// Why bytes are no table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::store) enum Flaw {
    /// The seal is wrong: a torn or changed file. Nobody can use it, so it can be deleted.
    Torn,
    /// The seal is right, but a number in it cannot be. Somebody else may know the form.
    Strange,
}

/// The bytes of a table. The keys of `rows` rise, and all of it fits the limit of a table.
pub(in crate::store) fn build(head: &Head, rows: &[(&Key, &[u8])]) -> Vec<u8> {
    let values: usize = rows.iter().map(|(_, value)| value.len()).sum();
    let length = EMPTY + rows.len() * PER_ROW + values;
    let mut bytes = Vec::with_capacity(length);
    bytes.extend_from_slice(&MAGIC);
    bytes.extend_from_slice(&head.kind.to_le_bytes());
    bytes.extend_from_slice(&head.version.to_le_bytes());
    bytes.extend_from_slice(&(length as u64).to_le_bytes());
    // The count in the low half and the zeros after it.
    bytes.extend_from_slice(&(rows.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&head.context.0);
    for (key, _) in rows {
        bytes.extend_from_slice(&key.0);
    }
    let mut start = HEAD + PLACE + rows.len() * PER_ROW;
    bytes.extend_from_slice(&(start as u64).to_le_bytes());
    for (_, value) in rows {
        start += value.len();
        bytes.extend_from_slice(&(start as u64).to_le_bytes());
    }
    for (_, value) in rows {
        bytes.extend_from_slice(value);
    }
    let seal = crate::sha256::digest(&bytes);
    bytes.extend_from_slice(&seal);
    bytes
}

/// The name of the file: the first half of the seal. Equal rows so give an equal name.
pub(in crate::store) fn name(table: &[u8]) -> String {
    let seal = table.last_chunk::<SEAL>().copied().unwrap_or_default();
    format!("{}{TABLE}", hex(&seal[..16]))
}

/// Reads a table. A right seal does not replace the check of each number: it only says that the
/// bytes are those that somebody wrote.
pub(in crate::store) fn check(bytes: Vec<u8>) -> Result<(Head, StoredTable), Flaw> {
    let (body, seal) = bytes.split_last_chunk::<SEAL>().ok_or(Flaw::Torn)?;
    if crate::sha256::digest(body) != *seal {
        return Err(Flaw::Torn);
    }
    let (head, rows) = parts(body, bytes.len()).ok_or(Flaw::Strange)?;
    Ok((head, StoredTable { bytes, rows }))
}

type Rows = Vec<(Key, Range<usize>)>;

fn parts(body: &[u8], length: usize) -> Option<(Head, Rows)> {
    let (magic, rest) = body.split_first_chunk::<8>()?;
    let (kind, rest) = rest.split_first_chunk::<4>()?;
    let (version, rest) = rest.split_first_chunk::<4>()?;
    let (size, rest) = rest.split_first_chunk::<8>()?;
    let (count, rest) = rest.split_first_chunk::<4>()?;
    let (zeros, rest) = rest.split_first_chunk::<4>()?;
    let (context, rest) = rest.split_first_chunk::<32>()?;
    let sound = *magic == MAGIC && number(*size) == Some(length) && *zeros == [0; 4];
    let count = usize::try_from(u32::from_le_bytes(*count)).ok()?;
    let (keys, rest) = rest.split_at_checked(count.checked_mul(KEY)?)?;
    let (places, _) = rest.split_at_checked(count.checked_add(1)?.checked_mul(PLACE)?)?;
    if !sound {
        return None;
    }
    let head = Head {
        kind: u32::from_le_bytes(*kind),
        version: u32::from_le_bytes(*version),
        context: Context(*context),
    };
    let first = HEAD + PLACE + count * PER_ROW;
    let rows = rows(keys, places, first)?;
    let end = rows.last().map_or(first, |(_, place)| place.end);
    (end == body.len()).then_some((head, rows))
}

/// The keys with the places of their rows. The first row starts at `first`, and each next one
/// where the one before ends.
fn rows(keys: &[u8], places: &[u8], first: usize) -> Option<Rows> {
    let keys = keys.as_chunks::<KEY>().0;
    let (start, ends) = places.as_chunks::<PLACE>().0.split_first()?;
    if number(*start)? != first || !keys.is_sorted_by(|left, right| left < right) {
        return None;
    }
    let mut at = first;
    let mut rows = Vec::with_capacity(keys.len());
    for (key, end) in keys.iter().zip(ends) {
        let end = number(*end).filter(|&end| end >= at)?;
        rows.push((Key(*key), at..end));
        at = end;
    }
    Some(rows)
}

fn number(bytes: [u8; 8]) -> Option<usize> {
    usize::try_from(u64::from_le_bytes(bytes)).ok()
}
