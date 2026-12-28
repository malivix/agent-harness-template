//! The rows against histories that a case cannot write.

use super::sizes::earlier;
use crate::engine::answer::Origin;
use crate::engine::facts::{ChangeStatus, ObjectId};
use crate::engine::{CommitFacts, CommitKind, FileChange, History};

fn id(number: u8) -> ObjectId {
    ObjectId::from_bytes(&[number; 20]).unwrap()
}

/// A commit that adds `lines` to a product file and as many to a page.
fn commit(number: u8, parents: &[u8], lines: u32) -> CommitFacts {
    let file = |path: &str| FileChange {
        status: ChangeStatus::Modified,
        lines: Some((lines, 0)),
        path: path.into(),
        old_path: None,
    };
    let files = if parents.len() > 1 {
        Vec::new()
    } else {
        vec![file("docs/a.md"), file("src/a.rs")]
    };
    CommitFacts {
        id: id(number),
        parents: parents.iter().copied().map(id).collect(),
        time: 0,
        author: [0; 8],
        kind: CommitKind::Other,
        reverts: None,
        files,
    }
}

fn year(commits: Vec<CommitFacts>) -> History {
    History {
        commits,
        reaches_back_to: 0,
        complete: true,
        origin: Origin::Fresh,
    }
}

/// A merge is one change with the commits of its branch, and the commits of the branch are none of
/// their own. What stands after the start is the change itself.
#[test]
fn a_merge_counts_as_one_change() {
    let year = year(vec![
        commit(9, &[6], 500),
        commit(6, &[2, 5], 0),
        commit(5, &[4], 30),
        commit(4, &[1], 10),
        commit(2, &[1], 7),
        commit(1, &[], 3),
    ]);
    assert_eq!(earlier(&year, id(6)), [3.0, 7.0, 40.0]);
    assert_eq!(earlier(&year, id(2)), [3.0, 7.0]);
    assert_eq!(earlier(&year, id(8)), [0.0; 0]);
}

/// The branch of the merge began before the year, so its size is not known.
#[test]
fn a_change_that_began_before_the_year_is_left_out() {
    let year = year(vec![
        commit(6, &[2, 5], 0),
        commit(5, &[4], 30),
        commit(2, &[1], 7),
    ]);
    assert_eq!(earlier(&year, id(6)), [7.0]);
}
