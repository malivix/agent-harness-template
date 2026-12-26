//! What stands on the disk: one look at many files, and the bytes of one.

use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::class::MARK_BYTES;
use crate::engine::Limits;
use crate::engine::answer::Reason;
use crate::engine::facts::{FileLook, FileStamp};

/// Two edits closer than this can get the same time from the system.
const TICK: Duration = Duration::from_millis(20);

fn is_absence(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// Those folders on the way to `paths` that are links. What stands behind one is no file of this
/// project, and Git says that the files below it are gone.
pub(super) fn linked_folders<'a>(
    root: &Path,
    paths: impl Iterator<Item = &'a Path>,
    threads: usize,
) -> HashSet<&'a Path> {
    let mut folders = HashSet::new();
    for path in paths {
        for folder in path.ancestors().skip(1) {
            // Whoever put it in did the same with the folders above.
            if folder == Path::new("") || !folders.insert(folder) {
                break;
            }
        }
    }
    let folders: Vec<&Path> = folders.into_iter().collect();
    let are_links = each(&folders, threads, |folder| root.join(folder).is_symlink());
    let folders = folders.into_iter().zip(are_links);
    folders
        .filter_map(|(folder, is_link)| is_link.then_some(folder))
        .collect()
}

/// Looks at `path` below `root`. A file behind one of the `linked` folders is absent.
pub(super) fn look_below(root: &Path, path: &Path, linked: &HashSet<&Path>) -> FileLook {
    if !linked.is_empty() && path.ancestors().any(|folder| linked.contains(folder)) {
        return FileLook::Absent;
    }
    look(&root.join(path))
}

/// Looks at a path, and not at what a link leads to.
pub(super) fn look(path: &Path) -> FileLook {
    match path.symlink_metadata() {
        Ok(facts) if facts.is_dir() => FileLook::Absent,
        Ok(facts) => FileLook::There(stamp(&facts)),
        Err(error) if is_absence(&error) => FileLook::Absent,
        Err(_) => FileLook::Refused,
    }
}

/// The size, or 0 when nobody knows it.
pub(super) fn size(look: FileLook) -> u64 {
    match look {
        FileLook::There(stamp) => stamp.size,
        FileLook::Unknown | FileLook::Absent | FileLook::Refused => 0,
    }
}

#[cfg(unix)]
fn stamp(facts: &Metadata) -> FileStamp {
    use std::os::unix::fs::MetadataExt as _;
    let seconds = u64::try_from(facts.ctime());
    let rest = u32::try_from(facts.ctime_nsec());
    let changed = seconds.ok().zip(rest.ok()).and_then(|(seconds, rest)| {
        SystemTime::UNIX_EPOCH.checked_add(Duration::new(seconds, rest))
    });
    FileStamp {
        size: facts.len(),
        is_regular: facts.is_file(),
        written: facts.modified().ok(),
        changed,
        inode: Some((facts.dev(), facts.ino())),
    }
}

#[cfg(not(unix))]
fn stamp(facts: &Metadata) -> FileStamp {
    FileStamp {
        size: facts.len(),
        is_regular: facts.is_file(),
        written: facts.modified().ok(),
        changed: facts.created().ok(),
        inode: None,
    }
}

/// Waits until a new edit of each of these files gets another time than the last one. That takes
/// at most [`TICK`], and only when a file was written just now.
pub(super) fn settle(looks: impl Iterator<Item = FileLook>) {
    let now = SystemTime::now();
    let ages = looks.filter_map(|look| match look {
        FileLook::There(stamp) => {
            let last = stamp.written.max(stamp.changed)?;
            now.duration_since(last).ok()
        }
        FileLook::Unknown | FileLook::Absent | FileLook::Refused => None,
    });
    if let Some(rest) = ages.min().and_then(|age| TICK.checked_sub(age)) {
        std::thread::sleep(rest);
    }
}

/// `work` for each item, in the order of the items, on at most `threads` threads.
pub(super) fn each<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let size = items.len().div_ceil(threads.max(1)).max(256);
    let run = |part: &[T]| part.iter().map(&work).collect::<Vec<R>>();
    if items.len() <= size {
        return run(items);
    }
    std::thread::scope(|scope| {
        let started: Vec<_> = items
            .chunks(size)
            .map(|part| {
                let thread = std::thread::Builder::new();
                (part, thread.spawn_scoped(scope, move || run(part)))
            })
            .collect();
        let mut all = Vec::with_capacity(items.len());
        for (part, thread) in started {
            // Without a thread, or after a fault in it, the part is done here.
            let done = thread.ok().and_then(|thread| thread.join().ok());
            all.extend(done.unwrap_or_else(|| run(part)));
        }
        all
    })
}

/// The first bytes of a file, for its marks. Empty when it cannot be read: whoever reads the
/// file later says so.
pub(super) fn start(path: &Path) -> Vec<u8> {
    let mut text = Vec::with_capacity(MARK_BYTES);
    let read =
        File::open(path).and_then(|file| file.take(MARK_BYTES as u64).read_to_end(&mut text));
    if read.is_err() {
        text.clear();
    }
    text
}

/// Puts a whole file into `into`. `before` is the look that says which state is meant.
///
/// # Errors
///
/// As [`ByteSource::read`](crate::engine::ByteSource::read), without the reason for a file that
/// Git hides.
pub(super) fn read(path: &PathBuf, before: FileLook, into: &mut Vec<u8>) -> Result<(), Reason> {
    into.clear();
    let stamp = match before {
        FileLook::Absent => return Err(Reason::ChangedMeanwhile),
        FileLook::There(stamp) if stamp.is_regular => stamp,
        FileLook::There(_) | FileLook::Refused | FileLook::Unknown => {
            return Err(Reason::Unreadable);
        }
    };
    let limit = Limits::FILE_BYTES as u64;
    if stamp.size > limit {
        return Err(Reason::TooLarge);
    }
    // Asked before it is opened: opening a pipe that stands there by now would wait for ever.
    if look(path) != before {
        return Err(Reason::ChangedMeanwhile);
    }
    let file = File::open(path).map_err(|error| {
        if is_absence(&error) {
            Reason::ChangedMeanwhile
        } else {
            Reason::Unreadable
        }
    })?;
    into.reserve(usize::try_from(stamp.size).unwrap_or(0).saturating_add(1));
    let count = (&file).take(limit + 1).read_to_end(into);
    let after = file.metadata().map(|facts| self::stamp(&facts));
    let count = count.map_err(|_error| Reason::Unreadable)?;
    if after.ok() != Some(stamp) || count as u64 != stamp.size {
        into.clear();
        return Err(Reason::ChangedMeanwhile);
    }
    Ok(())
}
