//! The files of a checkout at one moment, to see whether a program changed one while a check read
//! it.

use std::collections::BTreeSet;
use std::fs::Metadata;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::git;

/// Longer than one step of the clock of a file system: at most 10 ms on Linux, and 1 ns on APFS.
const TICK: Duration = Duration::from_millis(20);

/// The commit, the index, and each file that Git tracks or would add, with all folders on the way
/// to it. The file system notes each write of a file, and in the folder each file that comes or
/// goes. So two equal values also say that no file came and went in between. Files that Git
/// ignores are not looked at.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Tree {
    head: Option<String>,
    listed: Vec<u8>,
    stamps: Vec<Option<Stamp>>,
}

/// Size, kind, place and times of one path. No program can set the time of the last change.
#[derive(Debug, PartialEq, Eq)]
struct Stamp([u64; 3], [i64; 4]);

impl Tree {
    /// `None` when the files cannot be listed or looked at, and with a submodule, whose files Git
    /// does not list.
    pub(super) fn read(root: &Path) -> Option<Self> {
        let listed = git::index_and_new(root).ok()?;
        let head = git::commit_of(root, "HEAD").ok()?;
        let mut paths: BTreeSet<PathBuf> = BTreeSet::new();
        for entry in listed
            .split(|byte| *byte == 0)
            .filter(|own| !own.is_empty())
        {
            if entry.starts_with(b"160000 ") {
                return None;
            }
            // A tracked file has its mode, ID and stage before a tab, a new one only its name.
            let tab = entry.iter().position(|byte| *byte == b'\t');
            let name = tab.map_or(entry, |tab| &entry[tab + 1..]);
            let path = git::path_of(name);
            let folders = path.ancestors().skip(1).map(Path::to_path_buf);
            for folder in folders {
                if !paths.insert(folder) {
                    break;
                }
            }
            paths.insert(path);
        }
        let stamps = paths.iter().map(|path| stamp(&root.join(path)));
        Some(Self {
            head,
            stamps: stamps.collect::<Option<_>>()?,
            listed,
        })
    }

    /// True when each path has stood since [`TICK`] before `now`. A file system counts time in
    /// steps, so a file that changed a moment ago can change again and keep the same time.
    pub(super) fn is_settled(&self, now: SystemTime) -> bool {
        let limit = now
            .checked_sub(TICK)
            .and_then(|limit| limit.duration_since(UNIX_EPOCH).ok());
        let Some(limit) = limit.and_then(|limit| i64::try_from(limit.as_nanos()).ok()) else {
            return false;
        };
        let changed = |Stamp(_, [.., s, ns]): &Stamp| s.saturating_mul(1_000_000_000) + ns;
        self.stamps.iter().flatten().all(|own| changed(own) < limit)
    }
}

/// The inner `None` says that nothing stands at `path`.
#[expect(clippy::option_option, reason = "gone and unreadable are not the same")]
fn stamp(path: &Path) -> Option<Option<Stamp>> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Some(Some(of(&meta))),
        Err(error) if error.kind() == ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
}

fn of(meta: &Metadata) -> Stamp {
    Stamp(
        [meta.ino(), meta.size(), meta.mode().into()],
        [
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime(),
            meta.ctime_nsec(),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_change_that_is_undone_is_still_a_change() {
        let fixture = Fixture::new("tree_a_change_that_is_undone");
        fixture.git_init();
        fixture.write("src/deep/a.txt", "one\n");
        fixture.write(".gitignore", "out/\n");
        fixture.commit("chore: start");
        fixture.write("new.txt", "new\n");
        fixture.write("out/log", "1\n");
        let root = fixture.root();
        let read = || Tree::read(root).unwrap();
        let unlink = |path: &str| std::fs::remove_file(root.join(path)).unwrap();
        assert_eq!(read(), read());
        let same = read();
        fixture.write("out/log", "22\n");
        fixture.write("out/more", "3\n");
        assert_eq!(read(), same, "a build writes such files all the time");
        let edits: [(&str, &dyn Fn()); 6] = [
            ("written again", &|| {
                fixture.write("src/deep/a.txt", "one\n");
            }),
            ("a new file edited", &|| fixture.write("new.txt", "old\n")),
            ("came and went", &|| {
                fixture.write("src/deep/b.txt", "x\n");
                unlink("src/deep/b.txt");
            }),
            ("came and went at the top", &|| {
                fixture.write("b.txt", "x\n");
                unlink("b.txt");
            }),
            ("staged", &|| drop(fixture.git(&["add", "new.txt"]))),
            ("committed", &|| drop(fixture.commit("feat: more"))),
        ];
        for (what, edit) in edits {
            let before = read();
            edit();
            assert_ne!(read(), before, "{what}");
        }
    }

    #[test]
    fn a_file_that_changed_a_moment_ago_is_not_settled() {
        let fixture = Fixture::new("tree_a_moment_ago");
        fixture.git_init();
        fixture.write("a.txt", "one\n");
        let tree = Tree::read(fixture.root()).unwrap();
        let meta = std::fs::metadata(fixture.root().join("a.txt")).unwrap();
        let written = meta.modified().unwrap();
        assert!(!tree.is_settled(written));
        assert!(!tree.is_settled(UNIX_EPOCH));
        assert!(tree.is_settled(written + Duration::from_secs(60)));
    }

    #[test]
    fn a_submodule_gives_no_answer() {
        let fixture = Fixture::new("tree_a_submodule");
        fixture.git_init();
        fixture.write("a.txt", "one\n");
        let commit = fixture.commit("chore: start");
        let entry = format!("160000,{commit},sub");
        assert!(Tree::read(fixture.root()).is_some());
        fixture.git(&["update-index", "--add", "--cacheinfo", &entry]);
        assert_eq!(Tree::read(fixture.root()), None);
    }
}
