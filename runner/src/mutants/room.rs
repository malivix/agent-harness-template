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
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::Refusal;
use inside::{Inside, PLAIN};

mod inside;

/// A room that nobody used for this long goes.
const UNUSED: Duration = Duration::from_hours(7 * 24);

/// The most bytes that all rooms keep together: 10 GiB. One room of a large project takes 1 to 3.
const MOST: u64 = 10 << 30;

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

/// The refusal for a disk without room.
pub(super) fn full() -> Refusal {
    Refusal::new("the disk is full", "make room on it")
}

fn failed(error: &std::io::Error) -> Refusal {
    if error.kind() == std::io::ErrorKind::StorageFull {
        return full();
    }
    Refusal::new(
        format!("the folder for the mutants cannot be used: {error}"),
        "let the cache folder of the user be written",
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
        let _time = lock.set_modified(SystemTime::now());
        sweep(&parent, &folder);
        let room = Self {
            folder,
            _lock: lock,
        };
        Inside(&parent)
            .folder(&room.folder)
            .map_err(|error| failed(&error))?;
        for own in [room.tree(), room.build().join("tmp"), room.log()] {
            room.folder_at(&own).map_err(|error| failed(&error))?;
        }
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
            let done = self.inside().remove(&own);
            done.and_then(|()| self.folder_at(&own))
                .map_err(|error| failed(&error))?;
        }
        Ok(())
    }

    /// The only way in which the runner writes here. See [`inside`].
    fn inside(&self) -> Inside<'_> {
        Inside(&self.folder)
    }

    /// Makes `path` in the room a real folder. Do it before a program may write in it: a link would
    /// open the folder that it names.
    pub(super) fn folder_at(&self, path: &Path) -> std::io::Result<()> {
        self.inside().folder(path)
    }

    /// Writes a new file at `path` in the room.
    pub(super) fn put(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.inside().put(path, bytes, PLAIN)
    }

    /// Writes a new script at `path` in the room.
    pub(super) fn put_script(&self, path: &Path, text: &str) -> std::io::Result<()> {
        self.inside().put(path, text.as_bytes(), 0o755)
    }

    /// Removes `path` in the room when it is there.
    pub(super) fn forget(&self, path: &Path) {
        let _absent = self.inside().remove(path);
    }

    /// True when nothing more fits on the disk.
    pub(super) fn is_full(&self) -> bool {
        let probe = self.log().join("probe");
        let done = self.put(&probe, &vec![1; 1 << 20]);
        self.forget(&probe);
        done.is_err_and(|error| error.kind() == std::io::ErrorKind::StorageFull)
    }

    /// Keeps all rooms together below [`MOST`] bytes.
    pub(super) fn keep_small(&self) {
        self.keep_below(MOST);
    }

    /// Removes rooms that nobody uses, the longest unused first, until all take at most `most` bytes.
    /// When this one is too large alone, what it has built goes.
    fn keep_below(&self, most: u64) {
        let parent = self.folder.parent().unwrap_or(&self.folder);
        let own = size(&self.folder);
        let mut others: Vec<(SystemTime, PathBuf, File, u64)> = locks(parent, &self.folder)
            .map(|(room, lock, used)| (used, room.clone(), lock, size(&room)))
            .collect();
        others.sort_by_key(|(used, ..)| *used);
        let mut all = others.iter().map(|(.., size)| size).sum::<u64>() + own;
        for (_, room, lock, size) in others {
            if all <= most {
                return;
            }
            if remove_room(&room, &lock) {
                all = all.saturating_sub(size);
            }
        }
        if own > most {
            self.forget(&self.build());
            self.forget(&self.tree());
            for folder in [self.tree(), self.build().join("tmp")] {
                let _next_run_makes_it = self.folder_at(&folder);
            }
        }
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
        let run = || -> std::io::Result<()> {
            self.folder_at(&tree)?;
            remove_others(&tree, &tree, files, changed)?;
            let mut real = BTreeSet::new();
            for file in files.iter().filter(|file| !changed.contains_key(*file)) {
                self.copy_one(&checkout.join(file), &tree.join(file), &mut real)?;
            }
            for (file, text) in changed {
                let to = tree.join(file);
                self.real_parent(&to, &mut real)?;
                if is_alone(&to) && std::fs::read(&to).is_ok_and(|old| old == text.as_bytes()) {
                    continue;
                }
                self.write(checkout, file, text)?;
            }
            Ok(())
        };
        run().map_err(|error| failed(&error))
    }

    /// Gives the copy of `file` the `text`, with the mode that it has in the `checkout`.
    pub(super) fn write(&self, checkout: &Path, file: &Path, text: &str) -> std::io::Result<()> {
        let meta = checkout.join(file).metadata();
        let mode = meta.map_or(PLAIN, |meta| meta.mode() & 0o777);
        let to = self.tree().join(file);
        self.inside().put(&to, text.as_bytes(), mode)
    }

    /// Makes the folder around `path` a real one. `real` holds those that are known to be.
    fn real_parent(&self, path: &Path, real: &mut BTreeSet<PathBuf>) -> std::io::Result<()> {
        let folder = path.parent().unwrap_or(path);
        if !real.contains(folder) {
            self.folder_at(folder)?;
            real.insert(folder.to_path_buf());
        }
        Ok(())
    }

    /// Copies one file or link, when it differs. A copy keeps the mode and gets the time of now, which
    /// is what a compiler needs to see.
    fn copy_one(
        &self,
        from: &Path,
        to: &Path,
        real: &mut BTreeSet<PathBuf>,
    ) -> std::io::Result<()> {
        // The list can name a file that is gone since, or a submodule.
        let Ok(meta) = from.symlink_metadata() else {
            return Ok(());
        };
        if !meta.is_symlink() && !meta.is_file() {
            return Ok(());
        }
        self.real_parent(to, real)?;
        if meta.is_symlink() {
            let target = std::fs::read_link(from)?;
            if std::fs::read_link(to).is_ok_and(|old| old == target) {
                return Ok(());
            }
            self.inside().remove(to)?;
            return std::os::unix::fs::symlink(target, to);
        }
        if is_alone(to)
            && to.symlink_metadata()?.len() == meta.len()
            && std::fs::read(from)? == std::fs::read(to)?
        {
            return Ok(());
        }
        let mut file = self.inside().file(to, meta.mode() & 0o777)?;
        std::io::copy(&mut File::open(from)?, &mut file)?;
        Ok(())
    }

    /// Reads a file of the room that only the runner writes.
    pub(super) fn note(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.join(name)).ok()
    }

    /// Removes what [`Room::keep_note`] kept.
    pub(super) fn drop_note(&self, name: &str) {
        self.forget(&self.folder.join(name));
    }

    /// Keeps `text` for the next run. Without it that one is only slower.
    pub(super) fn keep_note(&self, name: &str, text: &str) {
        let _kept = self.put(&self.folder.join(name), text.as_bytes());
    }
}

/// True for a file that has no second name. Another name can be one outside of the room.
fn is_alone(path: &Path) -> bool {
    let meta = path.symlink_metadata();
    meta.is_ok_and(|meta| meta.is_file() && meta.nlink() == 1)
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

/// Removes the rooms beside `own` that nobody used for long.
fn sweep(parent: &Path, own: &Path) {
    for (room, lock, used) in locks(parent, own) {
        if used.elapsed().is_ok_and(|age| age > UNUSED) {
            remove_room(&room, &lock);
        }
    }
}

/// The rooms beside `own`, each with its lock and the time when somebody last used it.
fn locks(parent: &Path, own: &Path) -> impl Iterator<Item = (PathBuf, File, SystemTime)> {
    let own = own.to_path_buf();
    let entries = std::fs::read_dir(parent).into_iter().flatten().flatten();
    entries.filter_map(move |entry| {
        let path = entry.path();
        let is_lock = path.extension().is_some_and(|ending| ending == LOCK);
        let room = path.with_extension("");
        if !is_lock || room == own || !is_file(&path) {
            return None;
        }
        let lock = File::open(&path).ok()?;
        let used = lock.metadata().and_then(|meta| meta.modified()).ok()?;
        Some((room, lock, used))
    })
}

/// Removes `room` unless another run has its `lock`.
fn remove_room(room: &Path, lock: &File) -> bool {
    let Some(parent) = room.parent().filter(|_| lock.try_lock().is_ok()) else {
        return false;
    };
    let is_gone = Inside(parent).remove(room).is_ok();
    let _lock = std::fs::remove_file(room.with_extension(LOCK));
    is_gone
}

/// The bytes that `path` takes on the disk, with all that is in it.
fn size(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else {
        return 0;
    };
    let own = meta.blocks().saturating_mul(512);
    if !meta.is_dir() {
        return own;
    }
    let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
    own + entries.map(|entry| size(&entry.path())).sum::<u64>()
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

    /// A room for the folder `app` of a fixture, and what lies beside both.
    struct Try {
        fixture: Fixture,
        checkout: PathBuf,
        room: Room,
    }

    impl Try {
        fn new(name: &str) -> Self {
            let fixture = Fixture::new(name);
            fixture.write("app/kept.txt", "kept");
            fixture.write("owner/file.txt", "mine");
            let checkout = fixture.root().join("app");
            let room = Room::open(&fixture.root().join("rooms"), &checkout, soon()).unwrap();
            Self {
                fixture,
                checkout,
                room,
            }
        }

        fn copy(&self, names: &[&str], changed: &[(&str, &str)]) {
            let files = names.iter().map(PathBuf::from).collect();
            let changed = changed
                .iter()
                .map(|(name, text)| (PathBuf::from(name), (*text).to_owned()));
            self.room
                .copy(&self.checkout, &files, &changed.collect())
                .unwrap();
        }

        fn owner(&self) -> PathBuf {
            self.fixture.root().join("owner")
        }

        /// Puts a link to `to` in place of `path`.
        fn swap(path: &Path, to: &Path) {
            if path.is_dir() {
                std::fs::remove_dir_all(path).unwrap();
            } else {
                let _absent = std::fs::remove_file(path);
            }
            std::os::unix::fs::symlink(to, path).unwrap();
        }

        /// The files of the owner are as they were, and no new one is beside them.
        fn assert_untouched(&self) {
            let names = std::fs::read_dir(self.owner()).unwrap();
            let names: Vec<_> = names.map(|own| own.unwrap().file_name()).collect();
            assert_eq!(names, ["file.txt"]);
            let text = std::fs::read_to_string(self.owner().join("file.txt")).unwrap();
            assert_eq!(text, "mine");
        }
    }

    #[test]
    fn a_link_that_became_a_file_does_not_lead_the_copy_outside() {
        let own = Try::new("mutants_room_link");
        let (link, target) = (own.checkout.join("link"), own.owner().join("file.txt"));
        std::os::unix::fs::symlink(&target, &link).unwrap();
        own.copy(&["kept.txt", "link"], &[]);
        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, "new").unwrap();
        own.copy(&["kept.txt", "link"], &[]);
        let copied = own.room.tree().join("link");
        assert!(is_file(&copied));
        assert_eq!(std::fs::read_to_string(&copied).unwrap(), "new");
        own.assert_untouched();
        // The same with the text of a mutant.
        Try::swap(&copied, &target);
        own.copy(&["kept.txt", "link"], &[("link", "mutated")]);
        assert_eq!(std::fs::read_to_string(&copied).unwrap(), "mutated");
        own.assert_untouched();
    }

    #[test]
    fn a_relative_link_arrives_as_a_link() {
        let own = Try::new("mutants_room_relative");
        std::os::unix::fs::symlink("kept.txt", own.checkout.join("link")).unwrap();
        let read = |name: &str| std::fs::read_link(own.room.tree().join(name)).unwrap();
        own.copy(&["kept.txt", "link"], &[]);
        assert_eq!(read("link"), Path::new("kept.txt"));
        // A file or a folder that a program has put in its place goes.
        let copied = own.room.tree().join("link");
        std::fs::remove_file(&copied).unwrap();
        std::fs::create_dir_all(copied.join("deep")).unwrap();
        std::fs::write(copied.join("deep/file"), "x").unwrap();
        own.copy(&["kept.txt", "link"], &[]);
        assert_eq!(read("link"), Path::new("kept.txt"));
        let kept = std::fs::read_to_string(own.room.tree().join("kept.txt"));
        assert_eq!(kept.unwrap(), "kept");
    }

    #[test]
    fn a_folder_that_a_mutant_made_a_link_does_not_lead_outside() {
        let own = Try::new("mutants_room_folder");
        own.fixture.write("app/a/b/file.txt", "mine");
        own.fixture.write("app/a/b/more.txt", "m");
        let names = ["kept.txt", "a/b/file.txt", "a/b/more.txt"];
        own.copy(&names, &[]);
        let tree = own.room.tree();
        for part in ["a/b", "a"] {
            Try::swap(&tree.join(part), &own.owner());
            own.copy(&names, &[("a/b/new.txt", "n")]);
            own.assert_untouched();
            assert!(is_file(&tree.join("a/b/file.txt")));
            assert!(!tree.join("a/b").symlink_metadata().unwrap().is_symlink());
            assert!(!tree.join("a").symlink_metadata().unwrap().is_symlink());
        }
        Try::swap(&tree, &own.owner());
        own.copy(&names, &[]);
        own.assert_untouched();
        assert!(is_file(&tree.join("a/b/file.txt")));
    }

    #[test]
    fn a_second_name_of_a_file_outside_is_not_written() {
        let own = Try::new("mutants_room_hard");
        own.copy(&["kept.txt"], &[]);
        let copied = own.room.tree().join("kept.txt");
        std::fs::remove_file(&copied).unwrap();
        std::fs::hard_link(own.owner().join("file.txt"), &copied).unwrap();
        own.copy(&["kept.txt"], &[]);
        assert_eq!(std::fs::read_to_string(&copied).unwrap(), "kept");
        own.assert_untouched();
        std::fs::remove_file(&copied).unwrap();
        std::fs::hard_link(own.owner().join("file.txt"), &copied).unwrap();
        own.copy(&["kept.txt"], &[("kept.txt", "mutated")]);
        own.assert_untouched();
    }

    /// A mutant can write in these folders, and so it can also put something else in their place.
    #[test]
    fn a_folder_for_programs_that_became_a_link_is_made_anew() {
        let own = Try::new("mutants_room_open");
        for to in [own.owner(), own.owner().join("none")] {
            for folder in [own.room.run(), own.room.home(), own.room.tmp()] {
                Try::swap(&folder, &to);
                own.room.clean().unwrap();
                assert!(!folder.symlink_metadata().unwrap().is_symlink());
                own.assert_untouched();
            }
        }
        Try::swap(&own.room.run(), &own.owner());
        own.room.put(&own.room.run().join("ask"), b"1").unwrap();
        own.room.forget(&own.room.run().join("file.txt"));
        own.assert_untouched();
        Try::swap(&own.room.build(), &own.owner());
        own.room
            .folder_at(&own.room.build().join("deep/tmp"))
            .unwrap();
        own.assert_untouched();
        own.room.put(&own.owner().join("other"), b"1").unwrap_err();
        let above = own.room.run().join("../../../owner/other");
        own.room.put(&above, b"1").unwrap_err();
        own.assert_untouched();
    }

    #[test]
    fn the_longest_unused_rooms_go_when_all_are_too_large() {
        let fixture = Fixture::new("mutants_room_size");
        let parent = fixture.root().join("rooms");
        let room = |name: &str| Room::open(&parent, Path::new(name), soon()).unwrap();
        let full = |own: &Room, size: usize| {
            let file = own.build().join("made");
            std::fs::write(file, vec![0; size]).unwrap();
        };
        let (old, used, mine) = (room("/old"), room("/used"), room("/own"));
        // A file system counts some kilobytes for each folder too, so the files are much larger.
        full(&old, 600_000);
        full(&used, 600_000);
        full(&mine, 600_000);
        let gone = old.folder().to_path_buf();
        drop(old);
        mine.keep_below(3_000_000);
        assert!(gone.exists());
        // A program that another test starts right now holds the lock of `old` until it has loaded.
        for _ in 0..200 {
            mine.keep_below(1_500_000);
            if !gone.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!gone.exists());
        assert!(used.build().join("made").exists(), "another run is in it");
        assert!(
            mine.build().join("made").exists(),
            "it is small enough alone"
        );
        mine.keep_below(500_000);
        assert!(!mine.build().join("made").exists());
        assert!(mine.build().join("tmp").exists());
    }

    #[test]
    fn a_full_disk_is_named() {
        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert_eq!(failed(&full).why, "the disk is full");
        let other = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(failed(&other).why.contains("cannot be used"));
    }
}
