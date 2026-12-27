//! Which side a missing file counts for.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::answer::{Gap, Reason};
use super::super::facts::{
    ByteOrigin, Change, FileId, FileLook, PathClass, SideSet, SourceFile, SourceSet,
};
use super::Unread;

fn gap(path: &str) -> Gap {
    Gap::file(&Arc::from(Path::new(path)), Reason::TooLarge)
}

fn set() -> SourceSet {
    let file = |path: &str, side| SourceFile {
        path: Arc::from(Path::new(path)),
        language: None,
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side,
        origin: ByteOrigin::Disk,
        size: 1,
        look: FileLook::Unknown,
    };
    let everywhere = SideSet::HEAD.with(SideSet::base(0));
    SourceSet {
        root: PathBuf::new(),
        files: vec![
            file("a.rs", SideSet::HEAD),
            file("a.rs", SideSet::base(0)),
            file("b.rs", everywhere),
        ],
        gaps: vec![gap("listed")],
        modules: Vec::new(),
        change: Change {
            head: None,
            bases: Err(Reason::NoMergeBase),
            files: Vec::new(),
            commits: Vec::new(),
        },
    }
}

#[test]
fn an_old_version_that_is_missing_leaves_the_head_alone() {
    let set = set();
    let mut unread = Unread::default();
    assert!(unread.is_empty());
    unread.add(Unread {
        files: vec![(FileId(1), gap("a.rs"))],
        list: Vec::new(),
    });
    assert_eq!(unread.of_side(&set, SideSet::HEAD), [gap("listed")]);
    let base = unread.of_side(&set, SideSet::base(0));
    assert_eq!(base, [gap("listed"), gap("a.rs")]);
}

#[test]
fn what_stands_on_no_certain_side_counts_for_all() {
    let set = set();
    let unread = Unread {
        files: vec![(FileId(2), gap("b.rs")), (FileId(9), gap("nowhere"))],
        list: vec![gap("new.rs")],
    };
    for side in [SideSet::HEAD, SideSet::base(0)] {
        let expected = [gap("listed"), gap("new.rs"), gap("b.rs"), gap("nowhere")];
        assert_eq!(unread.of_side(&set, side), expected);
    }
}
