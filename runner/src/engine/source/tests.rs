//! Lists, old versions and the second look, on real repositories.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use super::*;
use crate::engine::ByteSource as _;
use crate::engine::answer::LineRange;
use crate::engine::facts::{ChangeStatus, ChangedFile, PathClass, SourceFile};
use crate::fixture::{Fixture, Random};
use crate::git::tests::CALLS;

const BASE: usize = 0;

fn list(fixture: &Fixture, target: &str) -> SourceSet {
    sources_with(fixture.root(), Some(target), &Limits::gate(), &|_| None).unwrap()
}

/// A repository with these files in the first commit, on `main` and checked out on `feat`.
fn repository(name: &str, files: &[(&str, &str)]) -> Fixture {
    let fixture = Fixture::new(name);
    fixture.git_init();
    for (path, text) in files {
        fixture.write(path, text);
    }
    fixture.commit("base");
    fixture.branch("feat");
    fixture
}

/// The text of each file of one side, or why it is not known.
fn side(set: &SourceSet, side: SideSet) -> BTreeMap<PathBuf, Result<Vec<u8>, Reason>> {
    let bytes = Checkout::open(set).unwrap();
    let mut texts = BTreeMap::new();
    for file in set.files.iter().filter(|file| file.side.has(side)) {
        let mut text = Vec::new();
        let read = bytes.read(file, &mut text);
        let before = texts.insert(file.path.to_path_buf(), read.map(|()| text));
        assert_eq!(before, None, "{} stands twice", file.path.display());
    }
    texts
}

fn text_of(set: &SourceSet, on: SideSet, path: &str) -> Result<String, Reason> {
    let mut texts = side(set, on);
    let text = texts
        .remove(Path::new(path))
        .unwrap_or(Err(Reason::NotBuilt))?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

fn versions<'a>(set: &'a SourceSet, path: &str) -> Vec<&'a SourceFile> {
    let files = set.files.iter();
    files
        .filter(|file| &*file.path == Path::new(path))
        .collect()
}

fn change<'a>(set: &'a SourceSet, path: &str) -> Option<&'a ChangedFile> {
    let mut files = set.change.files.iter();
    files.find(|file| &*file.path == Path::new(path))
}

fn lines(first: u32, last: u32) -> Vec<LineRange> {
    vec![LineRange { first, last }]
}

fn paths_of(unread: &Unread) -> Vec<&Path> {
    let files = unread.files.iter().map(|(_, gap)| gap);
    let gaps = files.chain(&unread.list);
    assert!(
        gaps.clone()
            .all(|gap| gap.reason == Reason::ChangedMeanwhile)
    );
    gaps.map(|gap| &*gap.path).collect()
}

/// Writes without a new time of the text, as an editor that wants to hide it would.
fn edit_with_old_time(path: &Path, text: &str) {
    let before = fs::metadata(path).unwrap();
    assert_eq!(before.len(), text.len() as u64, "an edit of equal length");
    fs::write(path, text).unwrap();
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(before.modified().unwrap()).unwrap();
}

#[test]
fn each_version_stands_once_with_its_sides() {
    let files = [
        ("a.rs", "1\n2\n3\n"),
        ("b.rs", "b\n"),
        ("gone.rs", "g\n"),
        ("old.rs", "x\ny\nz\n"),
    ];
    let fixture = repository("source_versions", &files);
    fixture.write("a.rs", "1\n3\n4\n5\n");
    fixture.git(&["mv", "old.rs", "new.rs"]);
    fixture.commit("change");
    fs::remove_file(fixture.root().join("gone.rs")).unwrap();
    fixture.write("later.rs", "n\n");
    fixture.write("ignored.rs", "i\n");
    fixture.write(".git/info/exclude", "ignored.rs\n");
    let set = list(&fixture, "main");

    let both = SideSet::HEAD.with(SideSet::base(BASE));
    let seen: Vec<(&str, SideSet)> = set
        .files
        .iter()
        .map(|file| (file.path.to_str().unwrap(), file.side))
        .collect();
    let (head, base) = (SideSet::HEAD, SideSet::base(BASE));
    let expected = [
        ("a.rs", head),
        ("a.rs", base),
        ("b.rs", both),
        ("gone.rs", base),
        ("later.rs", head),
        ("new.rs", head),
        ("old.rs", base),
    ];
    assert_eq!(seen, expected);
    assert_eq!(text_of(&set, base, "a.rs").unwrap(), "1\n2\n3\n");
    assert_eq!(text_of(&set, head, "a.rs").unwrap(), "1\n3\n4\n5\n");
    assert_eq!(text_of(&set, base, "gone.rs").unwrap(), "g\n");
    assert_eq!(versions(&set, "a.rs")[1].size, 6);

    let edit = change(&set, "a.rs").unwrap();
    assert_eq!((&edit.added, &edit.removed), (&lines(3, 4), &lines(2, 2)));
    let statuses: Vec<(&str, ChangeStatus)> = set
        .change
        .files
        .iter()
        .map(|file| (file.path.to_str().unwrap(), file.status))
        .collect();
    let with_status = [
        ("a.rs", ChangeStatus::Modified),
        ("gone.rs", ChangeStatus::Deleted),
        ("later.rs", ChangeStatus::Added),
        ("new.rs", ChangeStatus::Renamed),
    ];
    assert_eq!(statuses, with_status);
    assert_eq!(change(&set, "later.rs").unwrap().added, lines(1, 1));
    let moved = change(&set, "new.rs").unwrap();
    assert_eq!(moved.old_path.as_deref(), Some(Path::new("old.rs")));
    assert_eq!((moved.added.len(), moved.removed.len()), (0, 0));
    assert_eq!(set.change.commits.len(), 1);
    assert_eq!(set.gaps, []);
}

/// The row about commits accepts such a merge, as the step `commits` does.
#[test]
fn a_merge_of_the_default_branch_is_known_as_an_update() {
    let fixture = repository("source_update", &[("a.rs", "a\n")]);
    fixture.git(&["checkout", "-q", "-b", "topic"]);
    fixture.write("b.rs", "b\n");
    fixture.commit("feat: b");
    fixture.git(&["checkout", "-q", "-b", "other"]);
    fixture.write("c.rs", "c\n");
    fixture.commit("feat: c");
    fixture.git(&["checkout", "-q", "main"]);
    fixture.write("d.rs", "d\n");
    fixture.commit("feat: d");
    fixture.git(&["checkout", "-q", "topic"]);
    let merge = ["merge", "-q", "--no-ff", "--no-edit"];
    fixture.git(&[&merge[..], &["main"]].concat());
    fixture.git(&[&merge[..], &["other"]].concat());
    let set = list(&fixture, "main");
    let updated: Vec<_> = set.change.commits.iter().map(|one| &one.updated).collect();
    let merged = Some(Vec::new());
    assert_eq!(updated.iter().filter(|one| ***one == merged).count(), 1);
    assert_eq!(updated.iter().filter(|one| one.is_none()).count(), 3);
}

#[test]
fn a_file_that_left_the_index_is_compared_with_its_old_text() {
    let fixture = repository("source_left_index", &[("a.rs", "a\n"), ("b.rs", "b\n")]);
    fixture.git(&["rm", "-q", "--cached", "a.rs", "b.rs"]);
    fixture.write("b.rs", "b\nc\n");
    let set = list(&fixture, "main");
    assert_eq!(versions(&set, "a.rs").len(), 1, "nothing changed in it");
    assert_eq!(change(&set, "a.rs"), None);
    let edit = change(&set, "b.rs").unwrap();
    assert_eq!(
        (edit.status, &edit.added),
        (ChangeStatus::Modified, &lines(2, 2))
    );
}

#[test]
fn an_edit_that_git_hides_is_seen() {
    let files = [
        ("quiet.rs", "a\n"),
        ("skipped.rs", "a\n"),
        ("same.rs", "a\n"),
        ("moved.rs", "a\n"),
    ];
    let fixture = repository("source_hidden", &files);
    fixture.write("moved.rs", "a\nb\n");
    fixture.commit("a commit and a hidden edit");
    fixture.git(&["update-index", "--assume-unchanged", "quiet.rs", "moved.rs"]);
    fixture.git(&["update-index", "--skip-worktree", "skipped.rs", "same.rs"]);
    for path in ["quiet.rs", "skipped.rs", "moved.rs"] {
        fixture.write(path, "b\nc\n");
    }
    assert_eq!(fixture.git(&["status", "--short"]), "", "Git hides them");
    let set = list(&fixture, "main");
    for path in ["quiet.rs", "skipped.rs", "moved.rs"] {
        let [head, base] = versions(&set, path)[..] else {
            panic!("{path} has one version");
        };
        assert!(head.hidden && !base.hidden, "{path}");
        let edit = change(&set, path).unwrap();
        assert_eq!(
            (&edit.added, &edit.removed),
            (&lines(1, 2), &lines(1, 1)),
            "{path}"
        );
        assert_eq!(text_of(&set, SideSet::base(BASE), path).unwrap(), "a\n");
    }
    let [same] = versions(&set, "same.rs")[..] else {
        panic!("nobody edited it");
    };
    assert!(same.hidden && same.side.has(SideSet::base(BASE)));
    assert_eq!(change(&set, "same.rs"), None);
}

#[test]
fn a_file_outside_a_sparse_checkout_is_a_gap_and_its_old_text_is_not() {
    let fixture = repository("source_sparse", &[("in/a.rs", "a\n"), ("out/b.rs", "b\n")]);
    fixture.git(&["sparse-checkout", "set", "in"]);
    assert!(!fixture.root().join("out").exists());
    let set = list(&fixture, "main");
    assert_eq!(
        text_of(&set, SideSet::HEAD, "out/b.rs"),
        Err(Reason::HiddenByGit)
    );
    assert_eq!(
        text_of(&set, SideSet::base(BASE), "out/b.rs").unwrap(),
        "b\n"
    );
    assert_eq!(text_of(&set, SideSet::HEAD, "in/a.rs").unwrap(), "a\n");
    assert!(changed_since(&set).unwrap().is_empty());
    fixture.write("out/b.rs", "b\n");
    assert_eq!(
        paths_of(&changed_since(&set).unwrap()),
        [Path::new("out/b.rs")]
    );
}

#[test]
fn an_edit_of_equal_length_with_the_old_time_is_seen() {
    let files = [
        ("clean.rs", "a\n"),
        ("edited.rs", "a\n"),
        ("hidden.rs", "a\n"),
        ("still.rs", "a\n"),
    ];
    let fixture = repository("source_equal_length", &files);
    fixture.write("edited.rs", "b\n");
    fixture.write("untracked.rs", "b\n");
    fixture.git(&["update-index", "--assume-unchanged", "hidden.rs"]);
    let set = list(&fixture, "main");
    let bytes = Checkout::open(&set).unwrap();
    let mut text = Vec::new();
    for file in &set.files {
        bytes.read(file, &mut text).unwrap();
    }
    assert!(changed_since(&set).unwrap().is_empty());
    let edited = ["clean.rs", "edited.rs", "hidden.rs", "untracked.rs"];
    for path in edited {
        edit_with_old_time(&fixture.root().join(path), "c\n");
    }
    let unread = changed_since(&set).unwrap();
    assert_eq!(paths_of(&unread), edited.map(Path::new));
    assert_eq!(unread.of_side(&set, SideSet::HEAD).len(), 4);
    // Who reads such a file only now gets no text of another moment.
    for path in edited {
        let head = versions(&set, path)[0];
        assert_eq!(
            bytes.read(head, &mut text),
            Err(Reason::ChangedMeanwhile),
            "{path}"
        );
        assert_eq!(text, b"");
    }
}

#[test]
fn the_second_look_names_what_came_and_went() {
    let files = [
        ("a.rs", "a\n"),
        ("b.rs", "b\n"),
        ("c.rs", "c\n"),
        ("d.rs", "d\n"),
    ];
    let fixture = repository("source_second_look", &files);
    fs::remove_file(fixture.root().join("d.rs")).unwrap();
    let set = list(&fixture, "main");
    fixture.write("new.rs", "n\n");
    fixture.write("d.rs", "d\n");
    fs::remove_file(fixture.root().join("b.rs")).unwrap();
    // The same text again is no edit.
    fixture.write("c.rs", "c\n");
    let unread = changed_since(&set).unwrap();
    assert_eq!(unread.files.len(), 1);
    let expected = ["b.rs", "d.rs", "new.rs"].map(Path::new);
    assert_eq!(paths_of(&unread), expected);
}

#[test]
fn a_commit_during_the_run_changes_no_file() {
    let fixture = repository("source_commit_meanwhile", &[("a.rs", "a\n")]);
    fixture.write("a.rs", "b\n");
    let set = list(&fixture, "main");
    fixture.commit("the same bytes");
    assert!(changed_since(&set).unwrap().is_empty());
    fixture.git(&["checkout", "-q", "main"]);
    assert_eq!(paths_of(&changed_since(&set).unwrap()), [Path::new("a.rs")]);
}

#[test]
fn a_set_that_nobody_listed_has_no_second_look() {
    let fixture = repository("source_foreign_set", &[("a.rs", "a\n")]);
    let set = list(&fixture, "main");
    assert!(changed_since(&set).unwrap().is_empty());
    let mut other = set;
    other.files[0].look = FileLook::Unknown;
    changed_since(&other).unwrap_err();
}

#[test]
fn two_merge_bases_are_both_sides() {
    let fixture = repository(
        "source_two_bases",
        &[("a.rs", "0\n"), ("b.rs", "0\n"), ("c.rs", "0\n")],
    );
    fixture.write("a.rs", "0\nfeat\n");
    fixture.write("c.rs", "0\nfeat\n");
    let feat = fixture.commit("feat");
    fixture.git(&["checkout", "-q", "main"]);
    fixture.write("b.rs", "0\nmain\n");
    fixture.write("main.rs", "m\n");
    let main = fixture.commit("main");
    fixture.git(&["merge", "-q", "--no-edit", &feat]);
    fixture.commit("after");
    fixture.git(&["checkout", "-q", "feat"]);
    fixture.git(&["merge", "-q", "--no-edit", &main]);
    fixture.write("c.rs", "0\nmine\n");
    let set = list(&fixture, "main");

    let bases = set.change.bases.clone().unwrap();
    let mut expected = vec![feat, main];
    expected.sort();
    assert_eq!(bases, expected);
    for (position, base) in bases.iter().enumerate() {
        let texts = side(&set, SideSet::base(position));
        assert_eq!(texts, texts_at(&fixture, base), "base {position}");
    }
    assert_eq!(
        versions(&set, "c.rs").len(),
        3,
        "today's text is another one than both"
    );
    assert_eq!(versions(&set, "a.rs").len(), 2, "one base has today's text");
    let few = Limits {
        bases: 1,
        ..Limits::gate()
    };
    let few = sources_with(fixture.root(), Some("main"), &few, &|_| None).unwrap();
    assert_eq!(few.change.bases, Err(Reason::TooManyBases));
    assert!(few.files.iter().all(|file| file.origin == ByteOrigin::Disk));
}

/// Each file of a commit, by plain Git.
fn texts_at(fixture: &Fixture, commit: &str) -> BTreeMap<PathBuf, Result<Vec<u8>, Reason>> {
    let names = fixture.git(&["ls-tree", "-r", "-z", "--name-only", commit]);
    let names = names.split_terminator('\0');
    let text = |name: &str| {
        let mut show = crate::fixture::git_command();
        crate::fixture::isolate(&mut show, fixture.root());
        show.current_dir(fixture.root())
            .args(["show", &format!("{commit}:{name}")]);
        (PathBuf::from(name), Ok(show.output().unwrap().stdout))
    };
    names.map(text).collect()
}

/// Up to eight short lines of four kinds, so that versions share some.
fn short_text(random: &mut Random) -> String {
    let mut text = String::new();
    for _ in 0..random.below(9) {
        text.push_str(["0\n", "1\n", "2\n", "3\n"][random.below(4) as usize]);
    }
    text
}

/// The base by exchange equals a fresh reading of the base, whatever the change is.
#[test]
fn the_base_of_random_changes_equals_the_commit() {
    let mut random = Random::new(11);
    for round in 0..12 {
        let names = [
            "a.rs", "b/c.py", "b/d.go", "e.ts", "f.md", "g h.rs", "b-c.rs", "i.json",
        ];
        let fixture = Fixture::new(&format!("source_random_{round}"));
        fixture.git_init();
        for name in &names[..6] {
            fixture.write(name, &short_text(&mut random));
        }
        let base = fixture.commit("base");
        fixture.branch("feat");
        for step in 0..14 {
            let path = fixture.root().join(random.pick(&names).unwrap());
            match random.below(8) {
                0 => drop(fs::remove_file(&path)),
                1 => drop(fs::rename(
                    &path,
                    fixture.root().join(random.pick(&names).unwrap()),
                )),
                2 => drop(fixture.git(&["add", "-A"])),
                3 => drop(fixture.git(&["rm", "-q", "-r", "--cached", "--ignore-unmatch", "b"])),
                4 => drop(fixture.commit(&format!("step {step}"))),
                _ => fixture.write(random.pick(&names).unwrap(), &short_text(&mut random)),
            }
        }
        let set = list(&fixture, "main");
        assert_eq!(
            side(&set, SideSet::base(BASE)),
            texts_at(&fixture, &base),
            "round {round}"
        );
        let today = fixture.files().into_iter().map(|(path, content)| {
            let path = path.strip_prefix(fixture.root()).unwrap().to_path_buf();
            (path, Ok(content.into_bytes()))
        });
        assert_eq!(side(&set, SideSet::HEAD), today.collect(), "round {round}");
        assert!(changed_since(&set).unwrap().is_empty(), "round {round}");
        for file in &set.change.files {
            let is_new = file.status == ChangeStatus::Added;
            assert!(
                !is_new || file.removed.is_empty(),
                "round {round}: {file:?}"
            );
        }
    }
}

#[test]
fn a_run_with_one_base_starts_git_eight_times() {
    let fixture = repository("source_starts", &[("a.rs", "a\n"), ("b.rs", "b\n")]);
    let main = fixture.git(&["rev-parse", "main"]);
    fixture.write("a.rs", "b\n");
    fixture.commit("change");
    fixture.write("b.rs", "c\n");
    let run = || {
        CALLS.set(0);
        let set = sources_with(fixture.root(), None, &Limits::gate(), &|_| None).unwrap();
        assert_eq!(
            set.change.bases.as_ref().unwrap(),
            std::slice::from_ref(&main)
        );
        let bytes = Checkout::open(&set).unwrap();
        bytes
            .read(versions(&set, "a.rs")[1], &mut Vec::new())
            .unwrap();
        // Touched files need one more question than none.
        fs::write(fixture.root().join("same.rs"), "s\n").unwrap();
        assert!(!changed_since(&set).unwrap().is_empty());
        fs::remove_file(fixture.root().join("same.rs")).unwrap();
        CALLS.get()
    };
    // `main` moved on, so its merge base has to be asked for.
    fixture.git(&[
        "branch",
        "-q",
        "-f",
        "main",
        &fixture.git(&["commit-tree", "-p", &main, "-m", "x", "HEAD^{tree}"]),
    ]);
    assert_eq!(run(), 8);
    // No `origin/HEAD` and an `origin/main`: one more name, and no more starts.
    fixture.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    assert_eq!(run(), 8);
}

#[test]
fn a_touched_file_costs_one_more_start() {
    let fixture = repository("source_touched", &[("a.rs", "a\n"), ("b.rs", "b\n")]);
    fixture.write("b.rs", "c\n");
    fixture.commit("change");
    let set = list(&fixture, "main");
    fixture.write("a.rs", "a\n");
    CALLS.set(0);
    assert!(changed_since(&set).unwrap().is_empty());
    assert_eq!(CALLS.get(), 2);
}

#[test]
fn settings_of_the_user_and_attributes_change_nothing() {
    let files = [
        ("a.rs", "1\n2\n"),
        ("dir/b.rs", "1\n2\n3\n4\n5\n"),
        ("same.rs", "s\n"),
    ];
    let plain = repository("source_settings", &files);
    let change = || {
        plain.write("a.rs", "1\n3\n");
        plain.git(&["mv", "dir/b.rs", "dir/c.rs"]);
        plain.write("dir/c.rs", "1\n2\n3\n4\n6\n");
    };
    change();
    let before = list(&plain, "main");
    for (key, value) in [
        ("diff.external", "false"),
        ("diff.noprefix", "true"),
        ("diff.renames", "false"),
        ("diff.orderFile", "nowhere"),
        ("diff.relative", "false"),
        ("diff.autoRefreshIndex", "false"),
        ("diff.x.textconv", "false"),
        ("color.ui", "always"),
        ("core.quotePath", "true"),
        ("core.abbrev", "5"),
        ("core.trustctime", "false"),
        ("core.checkStat", "minimal"),
        ("status.showUntrackedFiles", "no"),
    ] {
        plain.git(&["config", key, value]);
    }
    // Stat data of the index is stale now, and the text is the same.
    plain.write("same.rs", "s\n");
    plain.write(
        ".git/info/attributes",
        "*.rs -diff\na.rs binary\n*.rs diff=x\n",
    );
    let after = list(&plain, "main");
    // Only the time of `same.rs` is another one.
    let without_look = |file: &SourceFile| SourceFile {
        look: FileLook::Unknown,
        ..file.clone()
    };
    let files_of = |set: &SourceSet| set.files.iter().map(without_look).collect::<Vec<_>>();
    assert_eq!(files_of(&before), files_of(&after));
    assert_eq!(before.change, after.change);
    assert_eq!(after.change.files.len(), 2);
    assert_eq!(after.change.files[0].added, lines(2, 2));
}

/// Line ends in one checkout follow its own attributes. Its files are the same ones.
#[test]
fn two_worktrees_with_other_attributes_give_the_same_change() {
    let fixture = repository(
        "source_worktrees",
        &[("a.rs", "1\n2\n"), ("b.rs", "1\n2\n")],
    );
    fixture.write("a.rs", "1\n3\n");
    let head = fixture.commit("change");
    let other = fixture.root().join("other");
    let attributes = fixture.root().join("crlf");
    fixture.write("crlf", "*.rs text eol=crlf -diff\n");
    fixture.write(".git/info/exclude", "other\ncrlf\n");
    let named = format!("core.attributesFile={}", attributes.display());
    fixture.git(&[
        "-c",
        &named,
        "worktree",
        "add",
        "-q",
        "--detach",
        other.to_str().unwrap(),
        &head,
    ]);
    assert_eq!(fs::read(other.join("b.rs")).unwrap(), b"1\r\n2\r\n");
    fs::write(other.join(".gitattributes"), "*.rs text eol=crlf -diff\n").unwrap();

    let here = list(&fixture, "main");
    let there = sources_with(&other, Some("main"), &Limits::gate(), &|_| None).unwrap();
    assert_eq!(change(&here, "a.rs"), change(&there, "a.rs"));
    assert_eq!(change(&there, "b.rs"), None);
    assert_eq!(versions(&there, "b.rs").len(), 1, "CR LF equals LF");
    assert!(changed_since(&there).unwrap().is_empty());
}

#[test]
fn a_change_cannot_take_its_files_out_of_view() {
    let mark = "// Code generated by x. DO NOT EDIT.\n";
    let made = format!("{mark}package a\n");
    let files = [
        ("a.go", "package a\n"),
        ("made.go", made.as_str()),
        ("b.go", "package b\n\nfunc F() {}\n"),
        ("vendor/old.go", "package v\n\nfunc V() {}\n"),
    ];
    let fixture = repository("source_generated", &files);
    fixture.write("a.go", &format!("{mark}package a\n"));
    fixture.write("new.go", &format!("{mark}package n\n"));
    fixture.write("vendor/sub/new.go", "package n\n");
    fixture.git(&["mv", "b.go", "b_moved.pb.go"]);
    let set = list(&fixture, "main");
    let class = |path: &str| {
        let head = versions(&set, path)[0];
        (head.class, head.new_class)
    };
    let generated = Some(PathClass::Generated);
    assert_eq!(
        class("a.go"),
        (PathClass::Product, generated),
        "it calls itself generated"
    );
    assert_eq!(
        class("new.go"),
        (PathClass::Product, generated),
        "a new file does"
    );
    assert_eq!(
        class("b_moved.pb.go"),
        (PathClass::Product, generated),
        "it got another name"
    );
    assert_eq!(class("made.go"), (PathClass::Generated, None));
    assert_eq!(class("vendor/sub/new.go"), (PathClass::Vendored, None));

    fixture.write("made.go", "package a\n\nfunc G() {}\n");
    fixture.git(&["mv", "vendor/old.go", "own.go"]);
    let later = list(&fixture, "main");
    // Somebody writes it by hand now. What stood there before is old, so both versions count.
    for (path, old) in [("made.go", "made.go"), ("own.go", "vendor/old.go")] {
        let head = versions(&later, path)[0];
        assert_eq!(
            (head.class, head.new_class),
            (PathClass::Product, None),
            "{path}"
        );
        let old = versions(&later, old).pop().unwrap();
        assert!(!old.side.has(SideSet::HEAD));
        assert_eq!(
            (old.class, old.new_class),
            (PathClass::Product, None),
            "{path}"
        );
    }
    fixture.git(&["rm", "-q", "-f", "own.go"]);
    let gone = list(&fixture, "main");
    assert_eq!(
        versions(&gone, "vendor/old.go")[0].class,
        PathClass::Vendored
    );

    let alone = sources_with(fixture.root(), Some("nope"), &Limits::gate(), &|_| None).unwrap();
    assert_eq!(
        versions(&alone, "new.go")[0].class,
        PathClass::Generated,
        "no base, today's rules"
    );
}

#[test]
fn bytes_that_are_no_utf8_come_as_they_are() {
    let fixture = repository("source_bytes", &[("a.txt", "a\n")]);
    let old = b"# -*- coding: latin-1 -*-\nname = '\xe9'\n";
    fs::write(fixture.root().join("latin.py"), old).unwrap();
    fs::write(fixture.root().join("data.bin"), b"\0\xff\n").unwrap();
    fixture.commit("old");
    fixture.git(&["branch", "-q", "-f", "main"]);
    let new = b"# -*- coding: latin-1 -*-\nname = '\xe8'\n";
    fs::write(fixture.root().join("latin.py"), new).unwrap();
    fs::write(fixture.root().join("data.bin"), b"\0\xfe\n").unwrap();
    let set = list(&fixture, "main");
    let text = |on| side(&set, on).remove(Path::new("latin.py")).unwrap();
    assert_eq!(text(SideSet::base(BASE)).unwrap(), old);
    assert_eq!(text(SideSet::HEAD).unwrap(), new);
    assert_eq!(change(&set, "latin.py").unwrap().added, lines(2, 2));
    assert_eq!(
        change(&set, "data.bin").unwrap().added,
        lines(1, u32::MAX),
        "it has no lines"
    );
}

/// macOS takes no such name on the disk, but Git can hold it at the base.
#[cfg(unix)]
#[test]
fn a_path_that_is_no_utf8_keeps_its_bytes() {
    use std::os::unix::ffi::OsStrExt as _;
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.py");
    let fixture = repository("source_path_bytes", &[("a.py", "a\n")]);
    let blob = fixture.git(&["rev-parse", "HEAD:a.py"]);
    let mut update = crate::fixture::git_command();
    crate::fixture::isolate(&mut update, fixture.root());
    update.current_dir(fixture.root());
    update
        .args(["update-index", "--add", "--cacheinfo", "100644", &blob])
        .arg(name);
    assert!(update.status().unwrap().success());
    fixture.git(&["-c", "user.name=x", "commit", "-q", "-m", "odd"]);
    fixture.git(&["branch", "-q", "-f", "main"]);
    let set = list(&fixture, "main");
    let on_base = side(&set, SideSet::base(BASE)).remove(Path::new(name));
    assert_eq!(on_base, Some(Ok(b"a\n".to_vec())));
    assert_eq!(set.change.files[0].status, ChangeStatus::Deleted);
}

#[test]
fn a_file_above_the_limit_is_named_and_not_compared() {
    let large = "a\n".repeat(Limits::FILE_BYTES / 2 + 1);
    let fixture = repository("source_large", &[("a.rs", &large), ("b.rs", "b\n")]);
    fixture.write("a.rs", "a\n");
    fixture.write("b.rs", &large);
    let set = list(&fixture, "main");
    let base = SideSet::base(BASE);
    assert_eq!(text_of(&set, base, "a.rs"), Err(Reason::TooLarge));
    assert_eq!(versions(&set, "a.rs")[1].size, large.len() as u64);
    assert_eq!(text_of(&set, SideSet::HEAD, "a.rs").unwrap(), "a\n");
    assert_eq!(text_of(&set, SideSet::HEAD, "b.rs"), Err(Reason::TooLarge));
    assert_eq!(
        text_of(&set, base, "b.rs").unwrap(),
        "b\n",
        "the pipe is at the right place"
    );
    assert_eq!(change(&set, "b.rs").unwrap().added, lines(1, u32::MAX));
}

#[cfg(unix)]
#[test]
fn links_and_pointers_are_named_and_not_followed() {
    let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 1\n";
    let fixture = repository("source_links", &[("a.rs", "a\n"), ("big.py", pointer)]);
    std::os::unix::fs::symlink("a.rs", fixture.root().join("link.rs")).unwrap();
    std::os::unix::fs::symlink("gone.rs", fixture.root().join("dead.rs")).unwrap();
    fixture.commit("links");
    fixture.git(&["branch", "-q", "-f", "main"]);
    fs::remove_file(fixture.root().join("dead.rs")).unwrap();
    let set = list(&fixture, "main");
    assert_eq!(
        text_of(&set, SideSet::HEAD, "link.rs"),
        Err(Reason::Unreadable)
    );
    assert_eq!(text_of(&set, SideSet::HEAD, "big.py"), Err(Reason::NotText));
    assert_eq!(versions(&set, "dead.rs").len(), 0);
    assert_eq!(
        change(&set, "dead.rs").unwrap().status,
        ChangeStatus::Deleted
    );
    // A pipe would never end.
    let path = fixture.root().join("pipe.rs");
    if std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .is_ok_and(|status| status.success())
    {
        let piped = sources_with(fixture.root(), Some("main"), &Limits::gate(), &|_| None).unwrap();
        for file in versions(&piped, "pipe.rs") {
            let bytes = Checkout::open(&piped).unwrap();
            assert_eq!(bytes.read(file, &mut Vec::new()), Err(Reason::Unreadable));
        }
    }
}

#[test]
fn a_repository_inside_this_one_is_a_gap() {
    let fixture = repository("source_modules", &[("a.rs", "a\n")]);
    for name in ["module", "other"] {
        fixture.write(&format!("{name}/b.rs"), "b\n");
        let inner = Fixture::new("source_modules_seed");
        inner.git_init();
        inner.write("b.rs", "b\n");
        inner.commit("inner");
        fs::rename(
            inner.root().join(".git"),
            fixture.root().join(name).join(".git"),
        )
        .unwrap();
    }
    fixture.git(&["-c", "advice.addEmbeddedRepo=false", "add", "module"]);
    let set = list(&fixture, "main");
    let gaps: Vec<(&Path, Reason)> = set
        .gaps
        .iter()
        .map(|gap| (&*gap.path, gap.reason))
        .collect();
    let unread = |name| (Path::new(name), Reason::PartUnread);
    assert_eq!(gaps, [unread("module"), unread("other")]);
    assert_eq!(set.files.len(), 1);
    assert!(changed_since(&set).unwrap().is_empty());

    fs::create_dir(fixture.root().join("third")).unwrap();
    let inner = fixture.root().join("other/.git");
    fs::rename(inner, fixture.root().join("third/.git")).unwrap();
    let later = changed_since(&set).unwrap();
    assert_eq!(
        paths_of(&later),
        [Path::new("other/b.rs"), Path::new("third")]
    );
}

/// With the same commit at the base and no edit inside it holds nothing new.
#[test]
fn a_submodule_is_old_only_while_it_stands_as_at_the_base() {
    let fixture = repository("source_old_module", &[("a.rs", "a\n")]);
    let inner = Fixture::new("source_old_module_seed");
    inner.git_init();
    inner.write("b.rs", "b\n");
    inner.commit("inner");
    fs::rename(inner.root(), fixture.root().join("module")).unwrap();
    fixture.git(&["-c", "advice.addEmbeddedRepo=false", "add", "module"]);
    fixture.commit("feat: add a submodule");
    let of = |base: &str| {
        let set = list(&fixture, base);
        assert!(changed_since(&set).unwrap().is_empty());
        let paths = |gaps: &[Gap]| gaps.iter().map(|gap| gap.path.to_path_buf()).collect();
        let (new, old): (Vec<PathBuf>, Vec<PathBuf>) = (paths(&set.gaps), paths(&set.modules));
        (new.len(), old.len())
    };
    assert_eq!(of("main"), (1, 0));
    assert_eq!(of("no-such-branch"), (1, 0));
    fixture.git(&["branch", "-f", "main"]);
    assert_eq!(of("main"), (0, 1));
    // Git was told not to look at it, so it says nothing about edits.
    for (hide, show) in [
        ("--assume-unchanged", "--no-assume-unchanged"),
        ("--skip-worktree", "--no-skip-worktree"),
    ] {
        fixture.git(&["update-index", hide, "module"]);
        assert_eq!(of("main"), (1, 0), "{hide}");
        fixture.git(&["update-index", show, "module"]);
    }
    assert_eq!(of("main"), (0, 1));
    fixture.write("module/new.rs", "n\n");
    assert_eq!(of("main"), (1, 0));
}

/// The files of a worktree belong to another task, and a run there looks at them.
#[test]
fn a_worktree_inside_this_checkout_is_no_gap() {
    let fixture = repository("source_worktree", &[("a.rs", "a\n")]);
    fixture.git(&["worktree", "add", "-q", "tasks/one", "main"]);
    let set = list(&fixture, "main");
    assert_eq!(set.gaps, []);
    assert_eq!(set.files.len(), 1);
    assert!(changed_since(&set).unwrap().is_empty());
}

#[test]
fn an_edit_between_the_look_and_the_differences_is_seen() {
    let fixture = repository("source_between", &[("a.rs", "a\n"), ("b.rs", "b\n")]);
    let path = fixture.root().join("a.rs");
    BETWEEN.set(Some(Box::new(move || {
        fs::write(path, "other\n").unwrap();
    })));
    let set = list(&fixture, "main");
    let is_in_change = change(&set, "a.rs").is_some();
    let later = changed_since(&set).unwrap();
    assert!(is_in_change || paths_of(&later) == [Path::new("a.rs")]);
}

/// A filter that makes the edited text equal to the old one, and leaves a mark when it runs.
#[cfg(unix)]
#[test]
fn a_filter_of_the_repository_neither_runs_nor_hides_an_edit() {
    let files = [("a.rs", "old\n"), ("b.rs", "b\n"), ("c.rs", "$Id$\n")];
    let fixture = repository("source_filter", &files);
    fixture.write(".gitattributes", "a.rs filter=x=y\nc.rs ident\n");
    fixture.commit("attributes");
    let mark = fixture.root().join(".git/ran");
    let program = format!("touch '{}'; echo old", mark.display());
    for key in ["clean", "process"] {
        fixture.git(&["config", &format!("filter.x=y.{key}"), &program]);
    }
    fixture.git(&["config", "filter.x=y.required", "true"]);
    fixture.write("a.rs", "new\n");
    fixture.write("c.rs", "$Id: hidden $\n");
    let set = list(&fixture, "main");
    for path in ["a.rs", "c.rs"] {
        let edit = change(&set, path).unwrap_or_else(|| panic!("{path} is not in the change"));
        assert_eq!(
            (&edit.added, &edit.removed),
            (&lines(1, 1), &lines(1, 1)),
            "{path}"
        );
        assert!(versions(&set, path)[0].hidden, "{path}");
    }
    assert!(change(&set, "b.rs").is_none());
    fixture.write("a.rs", "newer\n");
    let later = changed_since(&set).unwrap();
    assert_eq!(paths_of(&later), [Path::new("a.rs")]);
    assert!(!mark.exists(), "the filter ran");
}

/// Git LFS holds a pointer with the size and the hash, and the checkout has the content.
#[test]
fn a_file_is_what_its_pointer_says_only_with_the_same_content() {
    let pointer = |text: &[u8]| {
        let (id, size) = (crate::sha256::hex(text), text.len());
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{id}\nsize {size}\n")
    };
    let large = vec![b'x'; Limits::FILE_BYTES + 1];
    let (data, code, large_pointer) = (pointer(b"a,1\n"), pointer(b"ab\n"), pointer(&large));
    let files = [
        ("a.csv", data.as_str()),
        ("b.rs", code.as_str()),
        ("c.bin", large_pointer.as_str()),
    ];
    let fixture = repository("source_lfs", &files);
    fixture.write(".gitattributes", "* filter=lfs\n");
    fixture.commit("attributes");
    fixture.write("a.csv", "a,1\n");
    fixture.write("b.rs", "ab\n");
    fs::write(fixture.root().join("c.bin"), &large).unwrap();
    let set = list(&fixture, "main");
    for path in ["a.csv", "b.rs", "c.bin"] {
        assert!(change(&set, path).is_none(), "{path}");
    }
    // Nobody hashed the large one, so it is no pass.
    let gaps: Vec<_> = set
        .gaps
        .iter()
        .map(|gap| (&*gap.path, gap.reason))
        .collect();
    assert_eq!(gaps, [(Path::new("c.bin"), Reason::TooLarge)]);

    fixture.write("a.csv", "a,9\n");
    fixture.write("b.rs", "ac\n");
    fs::write(fixture.root().join("c.bin"), &large[1..]).unwrap();
    let edited = list(&fixture, "main");
    for path in ["a.csv", "b.rs", "c.bin"] {
        assert!(change(&edited, path).is_some(), "{path}");
    }
    assert_eq!(edited.gaps, []);
}

#[test]
fn a_worktree_setting_cannot_send_git_elsewhere() {
    let fixture = repository("source_elsewhere", &[("a.rs", "a\n")]);
    fixture.write(".git/elsewhere/a.rs", "a\n");
    let elsewhere = fixture.root().join(".git/elsewhere");
    fixture.git(&["config", "core.worktree", elsewhere.to_str().unwrap()]);
    fixture.write("a.rs", "changed\n");
    fixture.write("new.rs", "n\n");
    let set = list(&fixture, "main");
    assert!(change(&set, "a.rs").is_some());
    assert!(change(&set, "new.rs").is_some());
}

#[cfg(unix)]
#[test]
fn a_folder_that_became_a_link_is_not_followed() {
    let fixture = repository("source_linked", &[("dir/in/a.rs", "a\n"), ("b.rs", "b\n")]);
    let set = list(&fixture, "main");
    let root = fixture.root();
    fs::rename(root.join("dir"), root.join(".git/dir")).unwrap();
    std::os::unix::fs::symlink(".git/dir", root.join("dir")).unwrap();
    let later = changed_since(&set).unwrap();
    assert!(paths_of(&later).contains(&Path::new("dir/in/a.rs")));
    let new = list(&fixture, "main");
    let edit = change(&new, "dir/in/a.rs").unwrap();
    assert_eq!(edit.status, ChangeStatus::Deleted);
    assert!(!side(&new, SideSet::HEAD).contains_key(Path::new("dir/in/a.rs")));
}

#[test]
fn a_partial_clone_names_what_it_does_not_hold() {
    let old = "one\ntwo\nthree\nfour\nfive\nsix\n".repeat(4);
    let fixture = repository("source_partial", &[("a.rs", &old), ("b.rs", "b\n")]);
    let blob = fixture.git(&["rev-parse", "HEAD:a.rs"]);
    fixture.git(&["mv", "a.rs", "moved.rs"]);
    fixture.write("moved.rs", &format!("{old}more\n"));
    fixture.commit("change");
    let set = list(&fixture, "main");
    assert_eq!(
        change(&set, "moved.rs").unwrap().status,
        ChangeStatus::Renamed
    );

    // The remote holds each object and gives each one that is asked for.
    fixture.git(&["clone", "-q", "--bare", ".", ".git/full"]);
    let full = fixture.root().join(".git/full");
    let full = full.to_str().unwrap();
    fixture.git(&[
        "-C",
        full,
        "config",
        "uploadpack.allowAnySHA1InWant",
        "true",
    ]);
    fixture.git(&["-C", full, "config", "uploadpack.allowFilter", "true"]);
    let (folder, file) = blob.split_at(2);
    fs::remove_file(fixture.root().join(".git/objects").join(folder).join(file)).unwrap();
    let broken = sources_with(fixture.root(), Some("main"), &Limits::gate(), &|_| None);
    broken.unwrap_err();
    // Such a clone fetches a missing object when Git is asked for it, but not here.
    let url = format!("file://{full}");
    fixture.git(&["config", "remote.origin.url", &url]);
    fixture.git(&["config", "remote.origin.promisor", "true"]);
    fixture.write(".git/objects/pack/pack-1.promisor", "");
    let partial = list(&fixture, "main");
    assert_eq!(
        text_of(&partial, SideSet::base(BASE), "a.rs"),
        Err(Reason::PartialClone)
    );
    assert_eq!(
        text_of(&partial, SideSet::base(BASE), "b.rs").unwrap(),
        "b\n"
    );
    assert_eq!(
        change(&partial, "a.rs").unwrap().removed,
        lines(1, u32::MAX)
    );
    let fetched = fixture.git(&["cat-file", "-t", &blob]);
    assert_eq!(fetched, "blob", "a plain Git gets it");
}

#[test]
fn a_folder_without_git_has_files_and_no_base() {
    let fixture = Fixture::new("source_no_git");
    fixture.write("harness/project.toml", "[workspace]\nvcs = \"none\"\n");
    fixture.write("src/a.rs", "// @generated\n");
    let set = sources(fixture.root(), None, &Limits::gate()).unwrap();
    assert_eq!(
        (set.change.head.clone(), set.change.bases.clone()),
        (None, Err(Reason::NoMergeBase))
    );
    assert_eq!(set.files.len(), 2);
    assert_eq!(set.files[1].class, PathClass::Generated);
    assert_eq!(
        text_of(&set, SideSet::HEAD, "src/a.rs").unwrap(),
        "// @generated\n"
    );
    fixture.write("src/b.rs", "b\n");
    fixture.write("src/a.rs", "// @generatex\n");
    let unread = changed_since(&set).unwrap();
    assert_eq!(paths_of(&unread), ["src/a.rs", "src/b.rs"].map(Path::new));
    sources(&fixture.root().join("nowhere"), None, &Limits::gate()).unwrap_err();
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let fixture = Fixture::new("source_threads");
    fixture.git_init();
    for number in 0..700 {
        let text = if number % 7 == 0 {
            "// @generated\n"
        } else {
            "a\n"
        };
        fixture.write(&format!("d{}/f{number}.rs", number % 9), text);
    }
    fixture.commit("base");
    let with = |threads| {
        let limits = Limits {
            threads,
            ..Limits::gate()
        };
        sources_with(fixture.root(), Some("HEAD"), &limits, &|_| None).unwrap()
    };
    let one = with(1);
    assert_eq!(
        one.files
            .iter()
            .filter(|file| file.class == PathClass::Generated)
            .count(),
        100
    );
    assert_eq!(one, with(8));
    assert_eq!(one, with(0));
}

type Step = std::cell::RefCell<Option<Box<dyn FnOnce()>>>;

thread_local! {
    /// What a test does between the first look and the question for the differences.
    static BETWEEN: Step = const { std::cell::RefCell::new(None) };
}

pub(super) fn between_look_and_differences() {
    if let Some(work) = BETWEEN.with_borrow_mut(Option::take) {
        work();
    }
}
