//! The operations on files. Nothing else in the store touches the disk, so a test can stop or
//! fail each one: before it, and after it was done.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The ending of a file that is not finished. No reader looks at it.
pub(in crate::store) const PART: &str = ".part";

/// The ending of a table.
pub(in crate::store) const TABLE: &str = ".tab";

const CHUNK: usize = 256 << 10;

/// Something in a folder.
#[derive(Clone, Debug)]
pub(in crate::store) struct Entry {
    pub(in crate::store) name: String,
    pub(in crate::store) is_folder: bool,
    /// False for a link, a pipe and the like. They are left alone.
    pub(in crate::store) is_file: bool,
}

fn step<T>(work: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    #[cfg(test)]
    crate::store::tests::steps::step()?;
    let done = work()?;
    #[cfg(test)]
    crate::store::tests::steps::step()?;
    Ok(done)
}

/// True for a folder, false when nothing is there. Anything else is an error, links too.
pub(in crate::store) fn is_folder(path: &Path) -> io::Result<bool> {
    match step(|| fs::symlink_metadata(path)) {
        Ok(found) if found.is_dir() => Ok(true),
        Ok(_) => {
            let what = format!("{} is no plain folder", path.display());
            Err(io::Error::new(ErrorKind::NotADirectory, what))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Makes one folder. Another process may have made it.
pub(in crate::store) fn make_folder(path: &Path) -> io::Result<()> {
    match step(|| fs::create_dir(path)) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => return Err(error),
        Ok(()) | Err(_) => {}
    }
    if is_folder(path)? {
        Ok(())
    } else {
        Err(ErrorKind::NotFound.into())
    }
}

/// What is in a folder, by name, or an error: a list with a hole could make an old generation
/// look like the newest. Names that are no text are not ours.
pub(in crate::store) fn list(folder: &Path) -> io::Result<Vec<Entry>> {
    let read = || -> io::Result<Vec<Entry>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if let Ok(name) = entry.file_name().into_string() {
                found.push(Entry {
                    name,
                    is_folder: kind.is_dir(),
                    is_file: kind.is_file(),
                });
            }
        }
        found.sort_unstable_by(|left, right| left.name.cmp(&right.name));
        Ok(found)
    };
    match step(read) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        found => found,
    }
}

/// The size and the time of a plain file, or `None` for anything else.
pub(in crate::store) fn state(path: &Path) -> io::Result<Option<(u64, SystemTime)>> {
    let found = step(|| fs::symlink_metadata(path))?;
    if !found.is_file() {
        return Ok(None);
    }
    Ok(Some((found.len(), found.modified()?)))
}

/// At most `most` bytes and one more, so the caller sees when there are too many.
pub(in crate::store) fn read(path: &Path, size: usize, most: usize) -> io::Result<Vec<u8>> {
    step(|| {
        let mut bytes = Vec::with_capacity(size.min(most) + 1);
        let file = File::open(path)?;
        file.take(most as u64 + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

/// Writes `bytes` under another name in the folder `through` and then gives them their own. So
/// `target` has all of them or is not there. Nothing is flushed: after a power failure the seal
/// tells, and a flush costs more than the rows.
pub(in crate::store) fn put(target: &Path, bytes: &[u8], through: &Path) -> io::Result<()> {
    let part = through.join(part_name());
    let done = write_new(&part, bytes).and_then(|()| step(|| fs::rename(&part, target)));
    if done.is_err() {
        // What stays behind is removed after an hour.
        drop(remove(&part));
    }
    done
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = step(|| File::options().write(true).create_new(true).open(path))?;
    for chunk in bytes.chunks(CHUNK) {
        step(|| file.write_all(chunk))?;
    }
    Ok(())
}

/// A name that no other process and no earlier run uses.
fn part_name() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let time = time.unwrap_or_default().as_nanos();
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{time}-{count}{PART}", std::process::id())
}

pub(in crate::store) fn remove(path: &Path) -> io::Result<()> {
    step(|| fs::remove_file(path))
}

/// Removes a folder that is empty.
pub(in crate::store) fn remove_empty(path: &Path) -> io::Result<()> {
    step(|| fs::remove_dir(path))
}

/// Removes a folder with all that is in it. It follows no link.
pub(in crate::store) fn remove_all(path: &Path) -> io::Result<()> {
    step(|| fs::remove_dir_all(path))
}

/// Gives a file the time of now.
pub(in crate::store) fn touch(path: &Path) -> io::Result<()> {
    step(|| {
        let file = File::options().write(true).open(path)?;
        file.set_modified(SystemTime::now())
    })
}
