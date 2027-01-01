//! Cases the compact project fixture format cannot express.
use super::{ChangeStatus, History, Path, Reason, Work, collect};
use crate::engine::answer::Origin;
use crate::engine::facts::{FactSet, ObjectId};
use crate::engine::{CommitFacts, CommitKind, FileChange};
use std::collections::HashMap;

fn change(path: &str) -> FileChange {
    FileChange {
        status: ChangeStatus::Modified,
        path: path.into(),
        old_path: None,
        lines: Some((1, 1)),
    }
}
fn history() -> History {
    let commits = (0..70u8)
        .map(|id| CommitFacts {
            id: ObjectId::from_bytes(&[id; 20]).unwrap(),
            author: [0; 8],
            time: 0,
            kind: CommitKind::Other,
            parents: Vec::new(),
            reverts: None,
            files: vec![change("unrelated")],
        })
        .collect();
    History {
        commits,
        reaches_back_to: 0,
        complete: true,
        origin: Origin::Fresh,
    }
}
fn matches(year: &History) -> Result<bool, Reason> {
    let work = Work::new(100_000, None, FactSet::default());
    let names = HashMap::from([
        (Path::new("one"), 0),
        (Path::new("two"), 1),
        (Path::new("another"), 1),
    ]);
    collect(year, names, 2, &work)?.together(0, 1, &work)
}

#[test]
fn a_rename_preserves_the_old_edits_without_inventing_an_edit() {
    let mut year = history();
    for i in [3, 65] {
        year.commits[i].files = vec![change("old"), change("two"), change("another")];
    }
    let rename = FileChange {
        status: ChangeStatus::Renamed,
        old_path: Some("old".into()),
        lines: Some((0, 0)),
        ..change("one")
    };
    year.commits[2].files = vec![rename, change("two")];
    assert_eq!(matches(&year), Ok(false));
    year.commits[1].files = vec![change("one"), change("another")];
    assert_eq!(matches(&year), Ok(true));
    year.commits[2].files[0].status = ChangeStatus::Copied;
    assert_eq!(matches(&year), Ok(false));
}
#[test]
fn an_older_file_with_the_same_path_is_not_the_current_file() {
    let mut year = history();
    for i in [0, 1, 3] {
        year.commits[i].files = vec![change("one"), change("two")];
    }
    let mut removed = change("one");
    removed.status = ChangeStatus::Deleted;
    year.commits[2].files = vec![removed];
    assert_eq!(matches(&year), Ok(false));
}
#[test]
fn missing_history_and_partial_clones_cannot_clear_a_module() {
    let mut year = history();
    year.complete = false;
    assert_eq!(matches(&year), Err(Reason::ShallowHistory));
    year.complete = true;
    for commit in &mut year.commits {
        commit.files[0].lines = None;
    }
    assert_eq!(matches(&year), Err(Reason::PartialClone));
}

#[test]
fn additions_and_copies_do_not_inherit_the_reused_paths_edits() {
    for status in [ChangeStatus::Added, ChangeStatus::Copied] {
        let mut year = history();
        for i in [3, 4, 5] {
            year.commits[i].files = vec![change("one"), change("two")];
        }
        let mut created = change("one");
        created.status = status;
        if status == ChangeStatus::Copied {
            created.old_path = Some("other".into());
        }
        year.commits[2].files = vec![created, change("two")];
        assert_eq!(matches(&year), Ok(false), "{status:?}");
        for i in [0, 1] {
            year.commits[i].files = vec![change("one"), change("two")];
        }
        assert_eq!(matches(&year), Ok(true), "{status:?}");
    }
}
