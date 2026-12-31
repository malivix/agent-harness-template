//! A list from outside at one date: all its tables, or nothing.
mod dated;
#[cfg(test)]
mod tests;

use super::folder::{context_folder, disk, hex};
use super::table::{self, Head, Read};
use super::{Context, Key, Kind, StoreFault, StoreFolder, StoredRows, generation, publish};
use crate::sha256;
pub use dated::Snapshot;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const KIND: Kind = Kind::Outside;
type Seal = [u8; 32];
const MAX_PIECES: u64 = 2 * (table::ALL_TABLES / publish::TARGET as u64 + 1);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    source: String,
    date: String,
    context: Seal,
    count: usize,
    tables: Vec<Seal>,
}

fn index(source: &str) -> String {
    context_folder(&Context::new(KIND, &[b"index", source.as_bytes()]))
}

fn calendar(day: &str) -> bool {
    day.len() == 10
        && day
            .parse::<toml::value::Datetime>()
            .is_ok_and(|d| d.date.is_some() && d.time.is_none() && d.to_string() == day)
}

fn context<'a>(source: &str, date: &str, rows: impl Iterator<Item = publish::Row<'a>>) -> Context {
    // Bounded working space even for a list of many tiny rows.
    let mut group = Vec::new();
    let mut groups = Vec::new();
    for (key, value) in rows {
        group.extend_from_slice(&key.0);
        group.extend_from_slice(&sha256::digest(value));
        if group.len() >= 64 * 1024 {
            groups.extend_from_slice(&sha256::digest(&group));
            group.clear();
        }
    }
    groups.extend_from_slice(&sha256::digest(&group));
    Context::new(
        KIND,
        &[b"rows", source.as_bytes(), date.as_bytes(), &groups],
    )
}

fn filename(date: &str, bytes: &[u8]) -> String {
    format!("{date}-{}.list", sha256::hex(bytes))
}

/// Recognize only the names produced by this version of the outside-list writer.
pub(super) fn is_manifest(name: &str) -> bool {
    let Some((date, seal)) = name.strip_suffix(".list").and_then(|s| s.rsplit_once('-')) else {
        return false;
    };
    seal.len() == 64
        && seal
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        && calendar(date)
}

fn read_manifest(
    path: &Path,
    source: &str,
    left: &AtomicU64,
) -> Result<Option<(Manifest, std::time::SystemTime)>, StoreFault> {
    let Some((size, time)) = disk::state(path)? else {
        return Ok(None);
    };
    // A source has at most 65535 bytes, escaped by JSON at most sixfold.
    // Two consecutive pieces together exceed the writer's target.
    if size > 6 * u64::from(u16::MAX) + 1024 + MAX_PIECES * 132 {
        return Ok(None);
    }
    left.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
        n.checked_sub(size)
    })
    .map_err(|_left| StoreFault::ReadLimit)?;
    let length = usize::try_from(size).map_err(|_size| StoreFault::ReadLimit)?;
    let bytes = disk::read(path, length, length)?;
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let Ok(manifest) = serde_json::from_slice::<Manifest>(&bytes) else {
        return Ok(None);
    };
    let valid = bytes.len() == length
        && manifest.format == KIND.version()
        && manifest.source == source
        && manifest.tables.len() as u64 <= MAX_PIECES
        && filename(&manifest.date, &bytes) == name;
    Ok(valid.then_some((manifest, time)))
}

impl Manifest {
    fn open(
        self,
        folder: &StoreFolder,
        generation: &str,
        left: &AtomicU64,
    ) -> Result<Option<Snapshot>, StoreFault> {
        let id = Context(self.context);
        let head = Head::new(KIND, &id);
        let mut tables = Vec::new();
        if !self.tables.is_empty() {
            let Some(root) = folder.find(&[&KIND.folder(), generation, &context_folder(&id)])?
            else {
                return Ok(None);
            };
            let paths: Vec<_> = self
                .tables
                .iter()
                .map(|seal| root.join(table::name(seal)))
                .collect();
            let mut count = 0usize;
            for (seal, entry) in self.tables.iter().zip(table::read_limited(&paths, left)) {
                let (found, data) = match entry {
                    Read::Sound(found, data) => (found, data),
                    Read::Bad(error @ (StoreFault::ReadLimit | StoreFault::Io(_))) => {
                        return Err(error);
                    }
                    Read::Bad(_) | Read::Gone => return Ok(None),
                };
                if found != head || !data.bytes.ends_with(seal) || data.rows.is_empty() {
                    return Ok(None);
                }
                count += data.rows.len();
                tables.push(data);
            }
            if count != self.count {
                return Ok(None);
            }
        }
        let rows = StoredRows::new(KIND, id, generation.to_owned(), tables);
        if rows.len() != self.count
            || rows.clashes() != 0
            || context(&self.source, &self.date, rows.iter()) != id
        {
            return Ok(None);
        }
        Ok(Some(Snapshot {
            source: self.source,
            date: self.date,
            rows,
        }))
    }
}

/// The newest complete list of this source. Missing tables leave the older list intact.
///
/// # Errors
///
/// Reports filesystem errors and conflicting complete lists for the selected date.
pub fn newest(folder: &StoreFolder, source: &str) -> Result<Option<Snapshot>, StoreFault> {
    limited(folder, source, table::ALL_TABLES)
}

fn limited(
    folder: &StoreFolder,
    source: &str,
    budget: u64,
) -> Result<Option<Snapshot>, StoreFault> {
    since(folder, source, "", budget)
}

/// An import needs to check conflicts only from its date on. Two earlier
/// writers can disagree without preventing a later day from superseding both.
pub(crate) fn newest_since(
    folder: &StoreFolder,
    source: &str,
    date: &str,
) -> Result<Option<Snapshot>, StoreFault> {
    since(folder, source, date, table::ALL_TABLES)
}

fn since(
    folder: &StoreFolder,
    source: &str,
    date: &str,
    budget: u64,
) -> Result<Option<Snapshot>, StoreFault> {
    let generation = generation::newest(folder, KIND)?;
    let Some(place) = folder.find(&[&KIND.folder(), &generation, &index(source)])? else {
        return Ok(None);
    };
    let left = AtomicU64::new(budget);
    let mut latest: Option<Snapshot> = None;
    for entry in disk::list(&place)?.into_iter().rev() {
        if !entry.is_file || !is_manifest(&entry.name) {
            continue;
        }
        if entry.name.as_str() < date {
            break;
        }
        if latest
            .as_ref()
            .is_some_and(|s| !entry.name.starts_with(&s.date))
        {
            break;
        }
        let path = place.join(&entry.name);
        let (m, time) = match read_manifest(&path, source, &left) {
            Ok(Some(pair)) => pair,
            Ok(None) => continue,
            Err(StoreFault::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if let Some(data) = m.open(folder, &generation, &left)? {
            table::keep_young(&path, time);
            if let Some(prev) = &latest
                && prev.rows.context() != data.rows.context()
            {
                return Err(StoreFault::ConflictingLists);
            }
            latest = Some(data);
        }
    }
    Ok(latest)
}

/// Write all tables before publishing their manifest. No table of a previous
/// snapshot is inherited, even when the new set is empty.
///
/// # Errors
///
/// Reports invalid source names and dates, oversized lists and filesystem errors.
pub fn publish_snapshot(
    folder: &StoreFolder,
    source: &str,
    date: &str,
    rows: &BTreeMap<Key, Vec<u8>>,
) -> Result<(), StoreFault> {
    write_with_limit(folder, source, date, rows, super::STORE_BYTES)
}

fn write_with_limit(
    folder: &StoreFolder,
    source: &str,
    date: &str,
    rows: &BTreeMap<Key, Vec<u8>>,
    limit: u64,
) -> Result<(), StoreFault> {
    if source.is_empty() || source.len() > u16::MAX as usize || !calendar(date) {
        return Err(StoreFault::Astray("outside list".into()));
    }
    let generation = generation::newest(folder, KIND)?;
    let all: Vec<_> = rows.iter().map(|(k, v)| (k, v.as_slice())).collect();
    let pieces = publish::pieces(&all);
    let mut left = limit;
    for part in &pieces {
        let size = part.iter().fold(table::EMPTY, |n, (_, v)| {
            n.saturating_add(table::PER_ROW).saturating_add(v.len())
        });
        if size > table::LARGEST || size as u64 > left {
            return Err(StoreFault::TooLarge(all.len()));
        }
        left -= size as u64;
    }
    let id = context(source, date, all.iter().copied());
    let kind = KIND.folder();
    let context_name = context_folder(&id);
    let place = [kind.as_str(), &generation, &context_name];
    let head = Head::new(KIND, &id);
    let mut tables = Vec::new();
    let mut prepared = Vec::new();
    for part in pieces {
        let bytes = table::build(&head, part);
        tables.push(
            *bytes
                .last_chunk()
                .ok_or_else(|| StoreFault::Damaged(hex(&id.0)))?,
        );
        prepared.push(bytes);
    }
    let manifest = Manifest {
        format: KIND.version(),
        source: source.into(),
        date: date.into(),
        context: id.0,
        count: rows.len(),
        tables,
    };
    let text =
        serde_json::to_vec(&manifest).map_err(|_encoding| StoreFault::Damaged(hex(&id.0)))?;
    if text.len() as u64 > left {
        return Err(StoreFault::TooLarge(all.len()));
    }
    let at = folder.make(&[&kind, &generation, &index(source)])?;
    let target = at.join(filename(date, &text));
    let reserve = Reservation::for_list(&manifest, &at, &target, left - text.len() as u64)?;
    for bytes in prepared {
        let name = publish::table(folder, &place, &bytes)?;
        let file = folder.make(&place)?.join(name);
        if let Some((_, time)) = disk::state(&file)? {
            table::keep_young(&file, time);
        }
    }
    // A concurrent maintenance walk can remove the still empty index folder.
    folder.make(&[&kind, &generation, &index(source)])?;
    disk::put(&target, &text, &at)?;
    // The old complete list must survive when a new piece cannot be written.
    super::evict::make_room(folder, reserve.free, &reserve.keep)
}

struct Reservation {
    keep: BTreeSet<PathBuf>,
    free: u64,
}

impl Reservation {
    fn for_list(
        current: &Manifest,
        at: &Path,
        target: &Path,
        free: u64,
    ) -> Result<Self, StoreFault> {
        let mut result = Self {
            keep: BTreeSet::new(),
            free,
        };
        let root = at
            .parent()
            .ok_or_else(|| StoreFault::Astray("outside list".into()))?;
        result.keep.insert(target.to_owned());
        result.keep.extend(current.paths(root));
        let budget = AtomicU64::new(table::ALL_TABLES);
        // Reclamation may not settle a same-day disagreement or discard
        // a more recent list just because an older writer finished late.
        for entry in disk::list(at)? {
            if !entry.is_file
                || !is_manifest(&entry.name)
                || entry.name.as_str() < current.date.as_str()
            {
                continue;
            }
            let path = at.join(entry.name);
            if path == target {
                continue;
            }
            if let Some((other, _)) = read_manifest(&path, &current.source, &budget)? {
                result.hold(path)?;
                for piece in other.paths(root) {
                    result.hold(piece)?;
                }
            }
        }
        Ok(result)
    }

    fn hold(&mut self, path: PathBuf) -> Result<(), StoreFault> {
        if self.keep.contains(&path) {
            return Ok(());
        }
        match disk::state(&path) {
            Ok(Some((size, _))) => {
                self.free = self.free.checked_sub(size).ok_or(StoreFault::TooLarge(1))?;
                self.keep.insert(path);
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            Ok(None) | Err(_) => {}
        }
        Ok(())
    }
}

impl Manifest {
    fn paths(&self, root: &Path) -> impl Iterator<Item = PathBuf> {
        let dir = root.join(context_folder(&Context(self.context)));
        self.tables
            .iter()
            .map(move |seal| dir.join(table::name(seal)))
    }
}
