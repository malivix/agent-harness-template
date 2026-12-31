//! Clones that do not hold everything.

use super::super::super::answer::Origin;
use super::*;

/// A clone of `fixture` in its folder `clone`, with `args`.
fn clone(fixture: &Fixture, args: &[&str]) -> std::path::PathBuf {
    let url = format!("file://{}", fixture.root().display());
    fixture.git(&["config", "uploadpack.allowFilter", "true"]);
    fixture.git(
        &[
            &["clone", "--quiet", "--no-checkout"],
            args,
            &[&url, "clone"],
        ]
        .concat(),
    );
    fixture.root().join("clone")
}

#[test]
fn a_shallow_clone_leaves_out_the_commit_at_its_cut() {
    let fixture = Fixture::new("history_shallow");
    let head = full_repository(&fixture);
    let full = fresh_year(fixture.root(), &head);
    let root = clone(&fixture, &["--depth=3"]);
    let (year, _, notes) = with_store(&root, &head);
    assert!(!year.complete);
    assert_eq!(year.commits, full.commits[..2]);
    assert_eq!(notes, [""; 0]);
    // The rows are right, so the whole repository can use them later.
    let sources = |base: &str| {
        let base = fixture.git(&["rev-parse", base]);
        sources(&root, &head, Ok(vec![base]))
    };
    let change = HistoryScope::ThisChange;
    let found = history(&sources("HEAD~2"), change, &off(), &work()).unwrap();
    assert_eq!(found.commits, full.commits[..2]);
    // With only the head there is nothing to show.
    std::fs::write(root.join(".git/shallow"), format!("{head}\n")).unwrap();
    let nothing = history(&sources("HEAD~2"), HistoryScope::Year, &off(), &work());
    assert_eq!(nothing, Err(Reason::ShallowHistory));
}

#[test]
fn a_change_with_a_cut_in_it_is_not_known() {
    let fixture = Fixture::new("history_shallow_change");
    let head = full_repository(&fixture);
    let base = fixture.git(&["rev-parse", "HEAD~2"]);
    let root = clone(&fixture, &["--depth=2"]);
    // The base is not in the clone, and Git says so.
    let mut sources = sources(&root, &head, Ok(vec![base]));
    let without_base = history(&sources, HistoryScope::ThisChange, &off(), &work());
    assert_eq!(without_base, Err(Reason::Unreadable));
    // A side branch can be cut while the base is there.
    std::fs::write(root.join(".git/shallow"), format!("{head}\n")).unwrap();
    sources.change.bases = Ok(vec![fixture.git(&["rev-parse", "HEAD~1"])]);
    let found = history(&sources, HistoryScope::ThisChange, &off(), &work());
    assert_eq!(found, Err(Reason::ShallowHistory));
}

#[test]
fn a_partial_clone_gives_names_in_few_git_starts_and_fetches_nothing() {
    let fixture = Fixture::new("history_partial");
    let head = full_repository(&fixture);
    let full = fresh_year(fixture.root(), &head);
    let root = clone(&fixture, &["--filter=blob:none"]);
    let packs = || {
        std::fs::read_dir(root.join(".git/objects/pack"))
            .unwrap()
            .count()
    };
    let before = packs();
    let base = fixture.git(&["rev-parse", "HEAD~2"]);
    let sources = sources(&root, &head, Ok(vec![base]));
    crate::git::tests::CALLS.set(0);
    let store = store(&root);
    let found = history(&sources, HistoryScope::Year, &store, &work()).unwrap();
    // Work and not time: a start of Git for each commit would show here on any machine.
    assert_eq!(crate::git::tests::CALLS.get(), 3);
    assert!(found.commits.len() > 6, "{}", found.commits.len());
    assert_eq!((found.complete, found.origin), (true, Origin::Fresh));
    assert_eq!(found.commits.len(), full.commits.len());
    for (own, other) in found.commits.iter().zip(&full.commits) {
        assert_eq!(
            (own.id, own.kind, own.time),
            (other.id, other.kind, other.time)
        );
        assert!(own.files.iter().all(|file| file.lines.is_none()));
    }
    let lines = commit_lines(&sources, &found, &store, &work());
    assert_eq!(lines, Err(Reason::PartialClone));
    let change = history(&sources, HistoryScope::ThisChange, &store, &work()).unwrap();
    assert_eq!(change.commits, found.commits[..2]);
    assert_eq!(packs(), before);
    assert!(
        !root.join(".git/harness").exists(),
        "rows without lines are not stored"
    );
}

#[test]
fn a_clone_without_trees_is_named() {
    let fixture = Fixture::new("history_no_trees");
    let head = full_repository(&fixture);
    let root = clone(&fixture, &["--filter=tree:0"]);
    let sources = sources(&root, &head, Err(Reason::NoMergeBase));
    let found = history(&sources, HistoryScope::Year, &off(), &work());
    assert_eq!(found, Err(Reason::PartialClone));
}

#[test]
fn a_folder_without_git_and_a_damaged_repository_are_errors() {
    let fixture = Fixture::new("history_damaged");
    let head = full_repository(&fixture);
    let sources = sources(fixture.root(), &head, Err(Reason::NoMergeBase));
    let id = fixture.git(&["rev-parse", "HEAD:c.txt"]);
    let object = fixture
        .root()
        .join(format!(".git/objects/{}/{}", &id[..2], &id[2..]));
    std::fs::remove_file(object).unwrap();
    let store = store(fixture.root());
    let read = || history(&sources, HistoryScope::Year, &store, &work());
    assert_eq!(read(), Err(Reason::Unreadable));
    std::fs::rename(fixture.root().join(".git"), fixture.root().join("no-git")).unwrap();
    assert_eq!(read(), Err(Reason::Unreadable));
}

#[test]
fn replacements_require_a_complete_clone() {
    for (flag, reason) in [
        ("--depth=1", Reason::ShallowHistory),
        ("--filter=blob:none", Reason::PartialClone),
    ] {
        let fixture = Fixture::new("move_clone");
        fixture.git_init();
        fixture.write("app.py", "old()\n");
        fixture.commit("feat: call the library");
        fixture.write("app.py", "new()\n");
        let head = fixture.commit("refactor: use the replacement");
        let root = clone(&fixture, &[flag]);
        let set = sources(&root, &head, Err(Reason::NoMergeBase));
        let answer = history(&set, HistoryScope::Year, &off(), &work()).and_then(|past| {
            super::super::read_patches(&set, &past, &work(), &mut |_, _| panic!())
        });
        assert_eq!(answer, Err(reason));
    }
}
