//! Keeps the store small.
//!
//! It walks all kinds, also those of a runner with another version. Their tables go by the same
//! rules: when nobody has read them for long. So two runners that work in turn keep each other's.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::folder::disk::{self, PART, TABLE};
use super::{StoreFault, StoreFolder, generation};

/// The end of a run must not wait for it. The next run goes on. A test asks for the end of the walk,
/// also on a busy machine.
const TIME: Duration = Duration::from_millis(if cfg!(test) { 60_000 } else { 50 });
const HOUR: Duration = Duration::from_hours(1);
const MONTH: Duration = Duration::from_hours(30 * 24);

/// A file of the store.
#[derive(Debug)]
struct Found {
    age: Duration,
    size: u64,
    path: PathBuf,
}

/// Whether anybody can still read the tables of a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Live,
    /// An older generation.
    Dead,
}

/// What the walk has seen.
#[derive(Debug)]
struct Walk<'a> {
    reserved: &'a BTreeSet<PathBuf>,
    until: Instant,
    now: SystemTime,
    /// The tables that stay for now.
    live: Vec<Found>,
    /// Folders of contexts and dead generations, inner ones first. The empty ones go.
    folders: Vec<PathBuf>,
}

/// Drops what was not used for long, until at most `max_bytes` are left, and `.part` files that
/// are older than one hour.
pub(super) fn evict(folder: &StoreFolder, max_bytes: u64) -> Result<(), StoreFault> {
    make_room(folder, max_bytes, &BTreeSet::new())
}

/// The caller accounts for reserved paths separately, including reused pieces.
pub(super) fn make_room(
    folder: &StoreFolder,
    max_bytes: u64,
    reserved: &BTreeSet<PathBuf>,
) -> Result<(), StoreFault> {
    let Some(top) = folder.find(&[])? else {
        return Ok(());
    };
    let mut walk = Walk {
        reserved,
        until: Instant::now() + TIME,
        now: SystemTime::now(),
        live: Vec::new(),
        folders: Vec::new(),
    };
    walk.files(&top, Use::Live)?;
    for kind in disk::list(&top)?.iter().filter(|entry| entry.is_folder) {
        walk.kind(&top.join(&kind.name))?;
    }
    walk.shrink(max_bytes);
    for empty in &walk.folders {
        // It fails when something is in it. A writer that needs it makes it again.
        drop(disk::remove_empty(empty));
    }
    Ok(())
}

impl Walk<'_> {
    fn is_over(&self) -> bool {
        Instant::now() >= self.until
    }

    fn kind(&mut self, path: &Path) -> io::Result<()> {
        let mut generations = generation::all(path)?;
        let newest = generations.pop();
        let dead = generations.iter().map(|name| (name, Use::Dead));
        for (name, usage) in dead.chain(newest.iter().map(|name| (name, Use::Live))) {
            let place = path.join(name);
            for entry in disk::list(&place)?.iter().filter(|entry| entry.is_folder) {
                if self.is_over() {
                    return Ok(());
                }
                let context = place.join(&entry.name);
                self.files(&context, usage)?;
                self.folders.push(context);
            }
            if usage == Use::Dead {
                self.folders.push(place);
            }
        }
        Ok(())
    }

    /// Looks at the files of one folder and removes those that nobody can need.
    fn files(&mut self, folder: &Path, usage: Use) -> io::Result<()> {
        for entry in disk::list(folder)?.iter().filter(|entry| entry.is_file) {
            let is_part = entry.name.ends_with(PART);
            let list = super::snapshot::is_manifest(&entry.name)
                && folder
                    .ancestors()
                    .nth(2)
                    .is_some_and(|p| p.ends_with(super::Kind::Outside.folder()));
            // What we do not know is not ours.
            if self.is_over() || !(is_part || entry.name.ends_with(TABLE) || list) {
                continue;
            }
            let path = folder.join(&entry.name);
            if self.reserved.contains(&path) {
                continue;
            }
            // One that is gone now was removed by another run.
            let Ok(Some((size, time))) = disk::state(&path) else {
                continue;
            };
            let age = self.age(&path, time);
            let has_expired = match usage {
                Use::Live | Use::Dead if is_part => age > HOUR,
                Use::Live => age > MONTH,
                Use::Dead => true,
            };
            let is_removed = has_expired && disk::remove(&path).is_ok();
            if !is_removed && !is_part {
                self.live.push(Found { age, size, path });
            }
        }
        Ok(())
    }

    /// How long nobody has used a file. A time in the future comes from a wrong clock. It is
    /// corrected, or the file would stay for ever.
    fn age(&self, path: &Path, time: SystemTime) -> Duration {
        self.now.duration_since(time).unwrap_or_else(|early| {
            if early.duration() > HOUR {
                drop(disk::touch(path));
            }
            Duration::ZERO
        })
    }

    /// Drops the longest unused until the rest is 80 % of `max_bytes`, so that not each run has
    /// to drop something.
    fn shrink(&mut self, max_bytes: u64) {
        let sizes = self.live.iter().map(|found| found.size);
        let mut total = sizes.fold(0, u64::saturating_add);
        if total <= max_bytes {
            return;
        }
        let goal = max_bytes / 5 * 4;
        self.live.sort_unstable_by_key(|found| found.age);
        while total > goal && !self.is_over() {
            let Some(oldest) = self.live.pop() else {
                return;
            };
            if disk::remove(&oldest.path).is_ok() {
                total = total.saturating_sub(oldest.size);
            }
        }
    }
}
