//! History with a store: the same facts, whatever is in it.

use std::collections::BTreeMap;
use std::fs;

use super::super::super::answer::Origin;
use super::super::super::facts::ObjectId;
use super::super::fact::Fact as _;
use super::super::repository::Repository;
use super::super::{CommitKind, FileLines};
use super::*;
use crate::store::{Context, Key, Kind, codec};

fn context(root: &Path, head: &str, kind: Kind) -> Option<Context> {
    let repository = Repository::open(root, &ObjectId::parse(head).unwrap()).unwrap();
    let options = match kind {
        Kind::CommitLines => CommitLines::OPTIONS,
        Kind::Commits | Kind::Outside => CommitFacts::OPTIONS,
    };
    repository.context(kind, options)
}

/// How many rows of a kind the store has.
fn rows(root: &Path, head: &str, kind: Kind) -> usize {
    let context = context(root, head, kind).unwrap();
    store(root).rows(kind, &context).len()
}

#[test]
fn full_and_empty_and_no_store_give_the_same() {
    let fixture = Fixture::new("history_store_same");
    let head = full_repository(&fixture);
    let root = fixture.root();
    let plain = fresh_year(root, &head);
    let lines = {
        let sources = sources(root, &head, Err(Reason::NoMergeBase));
        commit_lines(&sources, &plain, &off(), &work()).unwrap()
    };
    let empty = with_store(root, &head);
    assert_eq!(empty, (plain.clone(), lines.clone(), Vec::new()));
    assert_eq!(rows(root, &head, Kind::Commits), 7);
    assert_eq!(rows(root, &head, Kind::CommitLines), 7);
    let (full, full_lines, notes) = with_store(root, &head);
    assert_eq!((&full.commits, &full_lines), (&plain.commits, &lines));
    let oldest = 1_767_225_600;
    assert_eq!(full.origin, Origin::Stored { oldest });
    assert_eq!(notes, [""; 0]);
    fixture.write("new", "x\n");
    let next = fixture.commit("feat: one more");
    let (more, _, _) = with_store(root, &next);
    assert_eq!(more.commits, fresh_year(root, &next).commits);
    assert_eq!(rows(root, &next, Kind::Commits), 8);
}

#[test]
fn two_worktrees_with_other_attributes_give_equal_rows() {
    let fixture = Fixture::new("history_two_worktrees");
    let head = full_repository(&fixture);
    fixture.git(&["worktree", "add", "--quiet", "--detach", "wt"]);
    let (one, two) = (fixture.root().to_owned(), fixture.root().join("wt"));
    fs::write(two.join(".gitattributes"), "* -diff\n*.dat diff\n").unwrap();
    let first = with_store(&one, &head);
    let second = with_store(&two, &head);
    assert_eq!(first, second);
    let tables = |root: &Path| {
        let context = context(root, &head, Kind::Commits).unwrap();
        let rows = store(root).rows(Kind::Commits, &context);
        let rows = rows.iter().map(|(key, row)| (*key, row.to_vec()));
        rows.collect::<BTreeMap<_, _>>()
    };
    assert_eq!(tables(&one), tables(&two));
    assert_eq!(tables(&one).len(), 7);
}

/// A false row with a right seal: somebody wrote it on purpose or by a fault of our own.
fn plant(root: &Path, head: &str, history: &History) {
    let context = context(root, head, Kind::Commits).unwrap();
    let store = store(root);
    let read = store.rows(Kind::Commits, &context);
    let rows = history.commits.iter().map(|commit| {
        let mut commit = commit.clone();
        commit.kind = CommitKind::Fix;
        commit.files.clear();
        (
            Key::of_commit(&commit.id),
            codec::commits::encode(&commit).unwrap(),
        )
    });
    store.add(&read, &rows.collect());
    assert_eq!(store.finish().notes, [""; 0]);
}

#[test]
fn a_change_never_opens_the_store() {
    let fixture = Fixture::new("history_change_no_store");
    let head = full_repository(&fixture);
    let root = fixture.root();
    let truth = fresh_year(root, &head);
    plant(root, &head, &truth);
    let base = fixture.git(&["rev-parse", "HEAD~2"]);
    let sources = sources(root, &head, Ok(vec![base]));
    // A second false value: whoever reads the store now gets a note.
    let context = context(root, &head, Kind::Commits).unwrap();
    let seeded = store(root);
    let old = seeded.rows(Kind::Commits, &context);
    let key = Key::of_commit(&truth.commits[0].id);
    seeded.add(&old, &BTreeMap::from([(key, vec![1])]));
    drop(seeded);
    let before = fixture.files();
    let store = store(root);
    let found = history(&sources, HistoryScope::ThisChange, &store, &work()).unwrap();
    assert_eq!(found.commits, truth.commits[..2]);
    assert_eq!(found.origin, Origin::Fresh);
    assert_eq!(store.finish().notes, [""; 0]);
    assert_eq!(fixture.files(), before);
}

#[test]
fn a_false_row_that_the_sample_finds_empties_the_store() {
    let fixture = Fixture::new("history_false_row");
    let head = full_repository(&fixture);
    let root = fixture.root();
    let truth = fresh_year(root, &head);
    plant(root, &head, &truth);
    // All rows are false, so each sample finds one.
    let (found, _, notes) = with_store(root, &head);
    assert_eq!(found, truth, "all is read again");
    assert_eq!(notes, ["store: a stored row was false; it starts anew"]);
    assert_eq!(rows(root, &head, Kind::Commits), 7, "all are stored again");
    let (again, _, no_notes) = with_store(root, &head);
    assert_eq!(again.commits, truth.commits);
    assert_eq!(no_notes, [""; 0]);
}

#[test]
fn stored_lines_that_do_not_fit_their_commit_are_read_again() {
    let fixture = Fixture::new("history_false_lines");
    let head = full_repository(&fixture);
    let root = fixture.root();
    let context = context(root, &head, Kind::CommitLines).unwrap();
    let truth = fresh_year(root, &head);
    let sources = sources(root, &head, Err(Reason::NoMergeBase));
    let lines = commit_lines(&sources, &truth, &off(), &work()).unwrap();
    let store = store(root);
    let read = store.rows(Kind::CommitLines, &context);
    let rows = lines.iter().map(|commit| {
        let mut commit = commit.clone();
        commit.files.push(FileLines::default());
        let row = codec::commit_lines::encode(&commit).unwrap();
        (Key::of_commit(&commit.id), row)
    });
    store.add(&read, &rows.collect());
    let stored = History {
        origin: Origin::Stored { oldest: 0 },
        ..truth
    };
    let found = commit_lines(&sources, &stored, &store, &work()).unwrap();
    assert_eq!(found, lines);
    // They were left out before anybody compared them with a new one.
    assert_eq!(store.finish().notes, [""; 0]);
}

/// Git reads these files whatever the options say, so nothing is stored while they have content.
#[test]
fn attributes_of_the_repository_turn_the_store_off() {
    let fixture = Fixture::new("history_info_attributes");
    let head = full_repository(&fixture);
    let root = fixture.root();
    fixture.write(".git/info/attributes", "\n");
    assert!(context(root, &head, Kind::Commits).is_some());
    fixture.write(".git/info/attributes", "*.txt -diff\n");
    assert_eq!(context(root, &head, Kind::Commits), None);
    let (found, _, notes) = with_store(root, &head);
    assert_eq!((found.origin, notes.len()), (Origin::Fresh, 0));
    assert!(!root.join(".git/harness").exists());
}

#[test]
fn what_was_read_before_the_end_of_the_time_is_stored() {
    use super::super::clock::Clock;
    use super::super::recall::{Recall, Trust};
    let fixture = Fixture::new("history_time_is_over");
    let head = full_repository(&fixture);
    let root = fixture.root();
    let ids: Vec<ObjectId> = fresh_year(root, &head)
        .commits
        .iter()
        .map(|it| it.id)
        .collect();
    let repository = Repository::open(root, &ids[0]).unwrap();
    let store = store(root);
    // The work ends in the middle: some commits were taken by then.
    let work = Work::new(12, None, FactSet::default());
    let recall = Recall {
        repository: &repository,
        store: &store,
        clock: &Clock::for_year(&work),
    };
    let too_much = recall.facts::<CommitFacts>(&ids, Trust::Stored, &|_| true);
    assert_eq!(too_much.map(|_| ()), Err(Reason::WorkLimit));
    let kept = rows(root, &head, Kind::Commits);
    assert!((1..7).contains(&kept), "{kept}");
    let over = super::work();
    let late = Recall {
        clock: &Clock::ending_now(&over),
        ..recall
    };
    let too_late = late.facts::<CommitFacts>(&ids, Trust::Stored, &|_| true);
    assert_eq!(too_late.map(|_| ()), Err(Reason::Deadline));
    drop(store);
    assert_eq!(
        with_store(root, &head).0.commits,
        fresh_year(root, &head).commits
    );
}
