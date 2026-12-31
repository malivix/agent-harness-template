//! History against another reading of the same repository, and against damage.

mod clones;
mod facts;
mod stored;
mod years;

use std::path::Path;

use super::super::Work;
use super::super::answer::Reason;
use super::super::facts::{Change, FactSet, SourceSet};
use super::{CommitFacts, CommitLines, History, HistoryScope, commit_lines, history};
use crate::fixture::Fixture;
use crate::store::{Store, StoreMode};

/// What package 1.1 will give for a checkout whose head is `head`.
fn sources(root: &Path, head: &str, bases: Result<Vec<String>, Reason>) -> SourceSet {
    SourceSet {
        root: root.to_owned(),
        files: Vec::new(),
        gaps: Vec::new(),
        modules: Vec::new(),
        change: Change {
            head: Some(head.to_owned()),
            bases,
            files: Vec::new(),
            commits: Vec::new(),
        },
    }
}

fn work() -> Work {
    Work::new(1 << 40, None, FactSet::default())
}

fn store(root: &Path) -> Store {
    let max_bytes = 256 << 20;
    // A worktree gets its own, so that two can be compared.
    Store::open(&git_folder(root), StoreMode::On { max_bytes })
}

fn git_folder(root: &Path) -> std::path::PathBuf {
    crate::git::folders(root).unwrap().0
}

fn off() -> Store {
    Store::open(Path::new("no-such-folder"), StoreMode::Off)
}

/// The commits of a year at `head`, without a store.
fn fresh_year(root: &Path, head: &str) -> History {
    let sources = sources(root, head, Err(Reason::NoMergeBase));
    history(&sources, HistoryScope::Year, &off(), &work()).unwrap()
}

/// The commits of a year and their lines, with the store below `root`, and the notes of the store.
fn with_store(root: &Path, head: &str) -> (History, Vec<CommitLines>, Vec<String>) {
    let sources = sources(root, head, Err(Reason::NoMergeBase));
    let store = store(root);
    let found = history(&sources, HistoryScope::Year, &store, &work()).unwrap();
    let lines = commit_lines(&sources, &found, &store, &work()).unwrap();
    (found, lines, store.finish().notes)
}

/// A repository with a commit of each kind and a file of each status. Returns its head.
fn full_repository(fixture: &Fixture) -> String {
    fixture.git_init();
    let lines: Vec<String> = (0..30).map(|line| format!("line {line}\n")).collect();
    let lines = lines.concat();
    fixture.write("a/b.txt", &lines);
    fixture.write("a.b", "x");
    fixture.write("bin.dat", "\0\u{1}\0");
    fixture.write("odd name\t\"ü\"\n.txt", "one\r\ntwo\r\n");
    fixture.write("kind", "text\n");
    fixture.write("empty", "");
    let first = fixture.commit("feat: the first one");
    fixture.git(&["checkout", "--quiet", "-b", "side"]);
    fixture.write("side.txt", "@@ -1 +1 @@\n-- a\n+++ b\ndiff --git a/x b/x\n");
    fixture.commit("Fix the side");
    fixture.git(&["checkout", "--quiet", "main"]);
    fixture.git(&["mv", "a/b.txt", "c.txt"]);
    fixture.write(
        "c.txt",
        &lines.replace("line 7\n", "line seven\nand more\n"),
    );
    fixture.write("bin.dat", "\0\u{2}\0");
    fixture.write("odd name\t\"ü\"\n.txt", "one\r\nthree");
    make_link(&fixture.root().join("kind"));
    let second = fixture.commit("refactor: move and change");
    fixture.git(&[
        "merge",
        "--quiet",
        "--no-ff",
        "-m",
        "Merge branch 'side'",
        "side",
    ]);
    fixture.git(&["rm", "--quiet", "side.txt", "a.b"]);
    fixture.commit(&format!("Revert \"a\"\n\nThis reverts commit {second}.\n"));
    fixture.commit("chore: nothing at all");
    // A text with a zero byte far behind its start is text for Git.
    fixture.write("late zero", &format!("{}\n\0\n@@\nend", "x".repeat(9_000)));
    let head = fixture.commit("fix: a late zero byte\n\nSigned-off-by: a\n");
    assert_ne!(first, head);
    head
}

/// Adds files that Git shows in other ways under other settings, and returns the new head.
fn add_hard_files(fixture: &Fixture) -> String {
    let tree = |ids: &str| {
        let link = format!("160000,{},sub", ids.repeat(20));
        fixture.git(&["add", "--all"]);
        fixture.git(&["update-index", "--add", "--cacheinfo", &link]);
        // Long ago for the author, so the two times of a commit differ.
        let date = "--date=2001-02-03T04:05:06Z";
        fixture.git(&["commit", "--quiet", "--message=feat: hard files", date]);
    };
    let block = |name: &str| format!("/*\n * {name}\n */\n{name}();\n\n");
    let numbers = |from: u32| -> String {
        let lines: Vec<String> = (from..from + 20).map(|line| format!("{line}\n")).collect();
        lines.concat()
    };
    fixture.write("many ways", "b\nc\na\nd\nd\nb\n");
    fixture.write("slides", &[block("a"), block("c")].concat());
    fixture.write("near", &numbers(100));
    fixture.write("move 1", &numbers(200));
    fixture.write("move 2", &numbers(300));
    fixture.write("no end", "one");
    fixture.write("empty lines", "\na\n\n");
    // A patch without context would leave out the equal end first and show other lines.
    let end: Vec<String> = (0..12).map(|line| format!("{line:0200}\n")).collect();
    let end = format!("{}z\nz\n", end.concat());
    fixture.write("long end", &format!("b\nb\nb\nb\nb\nb\nd\nb\na\na\n{end}"));
    tree("0a");
    fixture.write("many ways", "a\na\na\nd\ne\nc\n");
    fixture.write("slides", &[block("a"), block("b"), block("c")].concat());
    fixture.write(
        "near",
        &numbers(100).replace("105\n", "x\n").replace("108\n", "y\n"),
    );
    fixture.git(&["mv", "move 1", "moved 1"]);
    fixture.git(&["mv", "move 2", "moved 2"]);
    fixture.write("moved 1", &numbers(200).replace("205\n", "x\n"));
    fixture.write("moved 2", &numbers(300).replace("305\n", "x\n"));
    fixture.write("no end", "two\nthree");
    fixture.write("empty lines", "\nb\n\n");
    fixture.write("long end", &format!("c\nc\nd\na\nd\nc\na\na\nd\nd\n{end}"));
    tree("0b");
    fixture.git(&["rev-parse", "HEAD"])
}

/// Puts a commit with this text into the repository and gives its ID.
fn add_commit(fixture: &Fixture, text: &str) -> String {
    fixture.write(".git/new-commit", &format!("{}\n", text.trim_end()));
    let args = ["hash-object", "-t", "commit", "-w", ".git/new-commit"];
    fixture.git(&args)
}

fn make_link(path: &Path) {
    std::fs::remove_file(path).unwrap();
    std::os::unix::fs::symlink("c.txt", path).unwrap();
}

#[test]
fn patches_keep_separate_hunks_and_skip_non_source_files() {
    let fixture = Fixture::new("edited_calls");
    fixture.git_init();
    let code = "a()\nb()\nc()\nd()\ne()\n";
    for path in ["lib.py", "example.txt"] {
        fixture.write(path, code);
    }
    fixture.commit("feat: call the helpers");
    for path in ["lib.py", "example.txt"] {
        fixture.write(path, &code.replace('a', "alpha").replace('e', "omega"));
    }
    let head = fixture.commit("refactor: use the long names");
    let past = fresh_year(fixture.root(), &head);
    let set = sources(fixture.root(), &head, Err(Reason::NoMergeBase));
    let mut patches = Vec::new();
    super::read_patches(&set, &past, &work(), &mut |at, patch| {
        patches.push((at, patch.clone()));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        patches,
        vec![(
            0,
            vec![
                ("lib.py".into(), "a()\n".into(), "alpha()\n".into()),
                ("lib.py".into(), "e()\n".into(), "omega()\n".into())
            ]
        )]
    );
}

#[test]
fn the_change_cannot_establish_its_own_migration() {
    let fixture = Fixture::new("past_edits");
    fixture.git_init();
    fixture.write("app.py", &"from_here()\n".repeat(3));
    fixture.commit("feat: call the helpers");
    fixture.write("app.py", &"to_there()\n".repeat(3));
    let base = fixture.commit("refactor: migrate the calls");
    fixture.write("app.py", &"next_move()\n".repeat(3));
    let head = fixture.commit("refactor: propose a new move");
    let past = fresh_year(fixture.root(), &head);
    let mut set = sources(fixture.root(), &head, Ok(vec![base.clone()]));
    set.change.commits = crate::git::commits_to(fixture.root(), &base, &head).unwrap();
    let mut changes = Vec::new();
    super::read_patches(&set, &past, &work(), &mut |at, _| {
        changes.push(at);
        Ok(())
    })
    .unwrap();
    assert_eq!(changes, [1]);
}

#[test]
fn branch_dates_include_added_lines_in_the_change() {
    let fixture = Fixture::new("dated_switches");
    fixture.git_init();
    fixture.write("app.py", "def page():\n    return 1\n");
    let base = fixture.commit("feat: start with a short page");
    fixture.write(
        "app.py",
        "def page():\n    if wide_page: return 2\n    return 1\n",
    );
    fixture.write("other.py", "run()\n");
    let head = fixture.commit("feat: support wide pages");
    let past = fresh_year(fixture.root(), &head);
    let mut set = sources(fixture.root(), &head, Ok(vec![base.clone()]));
    set.change.commits = crate::git::commits_to(fixture.root(), &base, &head).unwrap();
    let mut changes = Vec::new();
    super::branch_lines(
        &set,
        &past,
        &work(),
        &[Path::new("app.py")].into(),
        &mut |at, patch| {
            changes.push((at, patch.clone()));
            Ok(())
        },
    )
    .unwrap();
    changes.sort();
    assert_eq!(
        changes,
        vec![
            (
                0,
                vec![(
                    "app.py".into(),
                    String::new(),
                    "    if wide_page: return 2\n".into()
                )]
            ),
            (
                1,
                vec![(
                    "app.py".into(),
                    String::new(),
                    "def page():\n    return 1\n".into()
                )]
            )
        ]
    );
}
