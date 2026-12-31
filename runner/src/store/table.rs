//! Reads tables from the disk.

mod bytes;

pub(super) use bytes::{EMPTY, Flaw, Head, PER_ROW, build, check, name};

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use super::folder::{context_folder, disk};
use super::{Context, Kind, StoreFault, StoreFolder, StoredRows, StoredTable, generation};

/// The most bytes in a table.
pub(super) const LARGEST: usize = 64 << 20;
/// The most bytes that are read at once. A store has at most half of it, so more is no store.
pub(super) const ALL_TABLES: u64 = 512 << 20;
const DAY: Duration = Duration::from_hours(24);

/// What became of a table.
#[derive(Debug)]
pub(super) enum Read {
    /// It passed all checks.
    Sound(Head, StoredTable),
    /// Another run deleted it.
    Gone,
    /// It is left out.
    Bad(StoreFault),
}

/// Reads all tables of the newest generation. A damaged table is left out and named, and the rows
/// of the others count. No folder is no fault: then there are no rows, in the first generation.
pub(super) fn load(
    folder: &StoreFolder,
    kind: Kind,
    context: &Context,
) -> (StoredRows, Vec<StoreFault>) {
    try_load(folder, kind, context).unwrap_or_else(|error| {
        let rows = StoredRows::none(kind, *context);
        (rows, vec![StoreFault::Io(error)])
    })
}

fn try_load(
    folder: &StoreFolder,
    kind: Kind,
    context: &Context,
) -> io::Result<(StoredRows, Vec<StoreFault>)> {
    let generation = generation::newest(folder, kind)?;
    let inner = context_folder(context);
    let folder_name = kind.folder();
    let place = [folder_name.as_str(), &generation, &inner];
    let expected = Head::new(kind, context);
    let (mut tables, mut faults) = (Vec::new(), Vec::new());
    let mut seen = BTreeSet::new();
    // Another run can join tables between the list and the reading. Its new table then stands in
    // a second list.
    for _ in 0..2 {
        let Some(at) = folder.find(&place)? else {
            break;
        };
        let mut names = names(&at)?;
        names.retain(|name| !seen.contains(name));
        let paths: Vec<PathBuf> = names.iter().map(|name| at.join(name)).collect();
        let mut is_gone = false;
        for (name, read) in names.into_iter().zip(read_all(&paths)) {
            match read {
                Read::Sound(head, table) if head == expected => tables.push(table),
                Read::Sound(..) => faults.push(StoreFault::Astray(name.clone())),
                Read::Bad(fault) => faults.push(fault),
                Read::Gone => {
                    is_gone = true;
                    continue;
                }
            }
            seen.insert(name);
        }
        if !is_gone {
            break;
        }
    }
    Ok((StoredRows::new(kind, *context, generation, tables), faults))
}

/// The names of the tables in a folder, sorted.
pub(super) fn names(folder: &Path) -> io::Result<Vec<String>> {
    let found = disk::list(folder)?.into_iter();
    let tables = found.filter(|entry| !entry.is_folder && entry.name.ends_with(disk::TABLE));
    Ok(tables.map(|entry| entry.name).collect())
}

/// Reads tables side by side, because their seals take most of the time. The answers stand in the
/// order of `paths`.
pub(super) fn read_all(paths: &[PathBuf]) -> Vec<Read> {
    read_limited(paths, &AtomicU64::new(ALL_TABLES))
}

/// Snapshots charge all candidates to one allowance.
pub(super) fn read_limited(paths: &[PathBuf], left: &AtomicU64) -> Vec<Read> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(path) = paths.get(at) else {
                return done;
            };
            done.push((at, read_one(path, left)));
        }
    };
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let helpers = paths.len().min(cores).min(8).saturating_sub(1);
    let mut all = std::thread::scope(|scope| {
        // Without a helper this thread reads all.
        let started: Vec<_> = (0..helpers)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(scope, work).ok())
            .collect();
        let mut all = work();
        for helper in started {
            all.extend(helper.join().unwrap_or_default());
        }
        all
    });
    all.sort_unstable_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, read)| read).collect()
}

fn read_one(path: &Path, left: &AtomicU64) -> Read {
    let name = || {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    let bad = |error: io::Error| {
        if error.kind() == io::ErrorKind::NotFound {
            Read::Gone
        } else {
            Read::Bad(StoreFault::Io(error))
        }
    };
    let (size, time) = match disk::state(path) {
        Ok(Some(state)) => state,
        Ok(None) => return Read::Bad(StoreFault::Astray(name())),
        Err(error) => return bad(error),
    };
    let size = match usize::try_from(size) {
        Ok(size) if size <= LARGEST => size,
        // Nobody has read it, so nobody knows whether its seal is wrong. It is not deleted.
        _ => return Read::Bad(StoreFault::Damaged(name())),
    };
    let taken = left.try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
        left.checked_sub(size as u64)
    });
    if taken.is_err() {
        return Read::Bad(StoreFault::ReadLimit);
    }
    let bytes = match disk::read(path, size, LARGEST) {
        Ok(bytes) => bytes,
        Err(error) => return bad(error),
    };
    match check(bytes) {
        Ok((head, table)) => {
            keep_young(path, time);
            Read::Sound(head, table)
        }
        Err(flaw) => {
            if flaw == Flaw::Torn {
                // When that fails, the next run names it again.
                drop(disk::remove(path));
            }
            Read::Bad(StoreFault::Damaged(name()))
        }
    }
}

/// A table that is read gets a new time once a day, because the oldest go first. In a folder that
/// cannot be written it keeps the old one.
pub(super) fn keep_young(path: &Path, time: SystemTime) {
    let is_young = SystemTime::now()
        .duration_since(time)
        .is_ok_and(|age| age < DAY);
    if !is_young {
        drop(disk::touch(path));
    }
}
