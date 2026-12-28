//! The `Room` type: the lasting folder in which the mutants of one checkout run.
//!
//! It lasts because a compiler throws its knowledge away when the path changes: the first build of a
//! large crate takes half a minute and each later one some seconds. It lies outside of the checkout,
//! so that no tool finds the project above it.
//!
//! | Folder | Holds | A test can write there |
//! | --- | --- | --- |
//! | `tree` | the copy of the checkout | only in each `target` beside a manifest |
//! | `build` | what the compiler made | only in `build/tmp` |
//! | `run`, `home`, `tmp` | what programs write | yes, and it is emptied before each mutant |
//! | `log` | output and status, as the runner sees them | no |

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::Refusal;

/// A room that nobody used for this long goes.
const UNUSED: Duration = Duration::from_hours(7 * 24);

/// How long a run waits for another one that uses the room.
const PAUSE: Duration = Duration::from_millis(100);

/// The ending of the lock beside a room.
const LOCK: &str = "lock";

/// The folder of one checkout.
#[derive(Debug)]
pub(super) struct Room {
    folder: PathBuf,
    _lock: File,
}

fn failed(error: &std::io::Error) -> Refusal {
    Refusal::new(
        format!("the folder for the mutants cannot be used: {error}"),
        "make room on the disk, and let the cache folder of the user be written",
    )
}

impl Room {
    /// The room of `checkout` below `parent`. It waits for another run in it until `until`.
    ///
    /// # Errors
    ///
    /// When it cannot be made or locked.
    pub(super) fn open(parent: &Path, checkout: &Path, until: Instant) -> Result<Self, Refusal> {
        let name = crate::sha256::hex(checkout.as_os_str().as_encoded_bytes());
        std::fs::create_dir_all(parent).map_err(|error| failed(&error))?;
        let parent = parent.canonicalize().map_err(|error| failed(&error))?;
        let folder = parent.join(&name[..16]);
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(folder.with_extension(LOCK))
            .map_err(|error| failed(&error))?;
        while lock.try_lock().is_err() {
            if Instant::now() >= until {
                return Err(Refusal::new(
                    "another run tries mutants in this checkout",
                    "wait for it",
                ));
            }
            std::thread::sleep(PAUSE);
        }
        let _time = lock.set_modified(std::time::SystemTime::now());
        sweep(&parent, &folder);
        let room = Self {
            folder,
            _lock: lock,
        };
        for own in [room.tree(), room.build(), room.log()] {
            std::fs::create_dir_all(own).map_err(|error| failed(&error))?;
        }
        std::fs::create_dir_all(room.build().join("tmp")).map_err(|error| failed(&error))?;
        room.clean()?;
        Ok(room)
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    pub(super) fn tree(&self) -> PathBuf {
        self.folder.join("tree")
    }

    pub(super) fn build(&self) -> PathBuf {
        self.folder.join("build")
    }

    /// For what a program tells the runner. A mutant can write there too, so it is only read.
    pub(super) fn run(&self) -> PathBuf {
        self.folder.join("run")
    }

    pub(super) fn log(&self) -> PathBuf {
        self.folder.join("log")
    }

    pub(super) fn home(&self) -> PathBuf {
        self.folder.join("home")
    }

    pub(super) fn tmp(&self) -> PathBuf {
        self.folder.join("tmp")
    }

    /// Empties what a program could write, so that no mutant meets what another one left.
    pub(super) fn clean(&self) -> Result<(), Refusal> {
        for own in [self.run(), self.home(), self.tmp()] {
            if own.exists() {
                std::fs::remove_dir_all(&own).map_err(|error| failed(&error))?;
            }
            std::fs::create_dir_all(&own).map_err(|error| failed(&error))?;
        }
        Ok(())
    }

    /// Makes `tree` hold the `files` of `checkout` and nothing else, with the text of `changed` in
    /// place of its own. A file with the right bytes stays as it is, so a compiler sees only what
    /// changed.
    pub(super) fn copy(
        &self,
        checkout: &Path,
        files: &BTreeSet<PathBuf>,
        changed: &BTreeMap<PathBuf, String>,
    ) -> Result<(), Refusal> {
        let tree = self.tree();
        remove_others(&tree, &tree, files, changed).map_err(|error| failed(&error))?;
        for file in files {
            if !changed.contains_key(file) {
                copy(&checkout.join(file), &tree.join(file)).map_err(|error| failed(&error))?;
            }
        }
        for (file, text) in changed {
            let to = tree.join(file);
            if std::fs::read(&to).is_ok_and(|old| old == text.as_bytes()) {
                continue;
            }
            parent(&to)
                .and_then(|()| std::fs::write(&to, text))
                .map_err(|error| failed(&error))?;
        }
        Ok(())
    }

    /// Reads a file of the room that only the runner writes.
    pub(super) fn note(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.join(name)).ok()
    }

    /// Keeps `text` for the next run. Without it that one is only slower.
    pub(super) fn keep_note(&self, name: &str, text: &str) {
        let _kept = std::fs::write(self.folder.join(name), text);
    }
}

fn parent(path: &Path) -> std::io::Result<()> {
    path.parent().map_or(Ok(()), std::fs::create_dir_all)
}

/// Copies one file or link, when it differs.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    // The list can name a file that is gone since, or a submodule.
    let Ok(meta) = from.symlink_metadata() else {
        return Ok(());
    };
    if meta.is_symlink() {
        let target = std::fs::read_link(from)?;
        if std::fs::read_link(to).is_ok_and(|old| old == target) {
            return Ok(());
        }
        if to.symlink_metadata().is_ok() {
            std::fs::remove_file(to)?;
        }
        parent(to)?;
        return std::os::unix::fs::symlink(target, to);
    }
    if !meta.is_file() {
        return Ok(());
    }
    let old = to.symlink_metadata();
    if old.is_ok_and(|old| old.is_file() && old.len() == meta.len())
        && std::fs::read(from)? == std::fs::read(to)?
    {
        return Ok(());
    }
    parent(to)?;
    std::fs::copy(from, to)?;
    // A copy keeps the mode and gets the time of now, which is what a compiler needs to see.
    Ok(())
}

/// Removes what is in the copy and not in the lists. A folder `target` beside a manifest belongs to the
/// tests. When the manifest is gone, it goes too: Cargo takes each folder of a workspace for a package.
fn remove_others(
    tree: &Path,
    folder: &Path,
    files: &BTreeSet<PathBuf>,
    changed: &BTreeMap<PathBuf, String>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            let manifest = folder.join("Cargo.toml");
            let manifest = manifest.strip_prefix(tree).unwrap_or(&manifest);
            if entry.file_name() != "target" || !files.contains(manifest) {
                remove_others(tree, &path, files, changed)?;
                // Only an empty one goes.
                let _kept = std::fs::remove_dir(&path);
            }
            continue;
        }
        let own = path.strip_prefix(tree).unwrap_or(&path);
        if !files.contains(own) && !changed.contains_key(own) {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Removes the rooms beside `own` that nobody used for long. One in use has its lock.
fn sweep(parent: &Path, own: &Path) {
    for entry in std::fs::read_dir(parent).into_iter().flatten().flatten() {
        let path = entry.path();
        let is_lock = path.extension().is_some_and(|ending| ending == LOCK);
        let room = path.with_extension("");
        if !is_lock || room == own || !is_file(&path) {
            continue;
        }
        let Ok(lock) = File::open(&path) else {
            continue;
        };
        let age = lock.metadata().and_then(|meta| meta.modified());
        let age = age.ok().and_then(|used| used.elapsed().ok());
        if age.is_some_and(|age| age > UNUSED) && lock.try_lock().is_ok() {
            let _room = std::fs::remove_dir_all(&room);
            let _lock = std::fs::remove_file(&path);
        }
    }
}

fn is_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_file())
}

/// The folder for all rooms: the cache folder of the user.
pub(super) fn parent_of_rooms() -> Option<PathBuf> {
    let named = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from);
    let named = named.filter(|path| path.is_absolute());
    let usual = || {
        let own = if cfg!(target_os = "macos") {
            "Library/Caches"
        } else {
            ".cache"
        };
        Some(std::env::home_dir()?.join(own))
    };
    Some(named.or_else(usual)?.join("harness").join("mutants"))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;
    use crate::fixture::Fixture;

    fn soon() -> Instant {
        Instant::now() + Duration::from_millis(50)
    }

    #[test]
    fn the_copy_has_the_files_and_only_touches_what_differs() {
        let fixture = Fixture::new("mutants_room_copy");
        fixture.write("app/a.txt", "a");
        fixture.write("app/b/c.txt", "c");
        fixture.write("app/gone.txt", "g");
        fixture.write("app/Cargo.toml", "");
        fixture.write("app/crates/old/Cargo.toml", "");
        let checkout = fixture.root().join("app");
        let room = Room::open(&fixture.root().join("rooms"), &checkout, soon()).unwrap();
        let files = |names: &[&str]| names.iter().map(PathBuf::from).collect::<BTreeSet<_>>();
        let none = BTreeMap::new();
        room.copy(
            &checkout,
            &files(&[
                "Cargo.toml",
                "a.txt",
                "b/c.txt",
                "gone.txt",
                "crates/old/Cargo.toml",
            ]),
            &none,
        )
        .unwrap();
        let time = |name: &str| {
            let meta = room.tree().join(name).metadata().unwrap();
            meta.modified().unwrap()
        };
        let before = time("a.txt");
        fixture.write("app/b/c.txt", "d");
        fixture.write("rooms/target-is-kept", "");
        std::fs::create_dir_all(room.tree().join("target")).unwrap();
        std::fs::write(room.tree().join("target/made"), "by a test").unwrap();
        std::fs::create_dir_all(room.tree().join("crates/old/target/deep")).unwrap();
        std::fs::write(room.tree().join("crates/old/target/deep/made"), "x").unwrap();
        let mutated = BTreeMap::from([(PathBuf::from("b/e.txt"), "e".to_owned())]);
        room.copy(
            &checkout,
            &files(&["Cargo.toml", "a.txt", "b/c.txt"]),
            &mutated,
        )
        .unwrap();
        let read = |name: &str| std::fs::read_to_string(room.tree().join(name)).ok();
        assert_eq!(time("a.txt"), before);
        assert_eq!(read("b/c.txt").as_deref(), Some("d"));
        assert_eq!(read("b/e.txt").as_deref(), Some("e"));
        assert_eq!(read("gone.txt"), None);
        assert!(read("target/made").is_some());
        // Cargo reads each folder in `crates` as a package.
        assert!(!room.tree().join("crates").exists());
    }

    #[test]
    fn a_room_in_use_is_not_shared_and_an_old_one_goes() {
        let fixture = Fixture::new("mutants_room_lock");
        let parent = fixture.root().join("rooms");
        let (one, two) = (Path::new("/one"), Path::new("/two"));
        let first = Room::open(&parent, one, soon()).unwrap();
        let refusal = Room::open(&parent, one, soon()).unwrap_err();
        assert!(refusal.why.starts_with("another run"), "{refusal:?}");
        let folder = first.folder().to_path_buf();
        let old = SystemTime::now() - UNUSED - Duration::from_secs(60);
        let lock = folder.with_extension(LOCK);
        let make_old = || {
            let file = OpenOptions::new().write(true).open(&lock).unwrap();
            file.set_modified(old).unwrap();
        };
        make_old();
        drop(Room::open(&parent, two, soon()).unwrap());
        assert!(folder.exists(), "it is in use");
        drop(first);
        // A program that another test starts can hold the lock until it has begun.
        let is_gone = (0..100).any(|_| {
            drop(Room::open(&parent, two, soon()).unwrap());
            std::thread::sleep(PAUSE);
            !folder.exists()
        });
        assert!(is_gone);
        assert!(!lock.exists());
    }
}
