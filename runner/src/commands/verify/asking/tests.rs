//! The name of the files that an adapter is asked about.

use std::os::unix::fs::symlink;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use super::*;
use crate::engine::Limits;
use crate::fixture::Fixture;

/// The name of the tree of `fixture`, whose change is what differs from `HEAD`.
fn name(fixture: &Fixture) -> String {
    let set = crate::engine::sources(fixture.root(), Some("HEAD"), &Limits::gate()).unwrap();
    assert_ne!(set.change.files, []);
    let (sender, receiver) = mpsc::sync_channel(1);
    // A read that never ends must not hold up the test.
    let read = move || sender.send(tree_of(&set));
    std::thread::Builder::new().spawn(read).unwrap();
    let name = receiver.recv_timeout(Duration::from_secs(60));
    name.expect("the name needs no end of a file")
}

fn project(name: &str) -> Fixture {
    let fixture = Fixture::new(&format!("asking_{name}"));
    fixture.git_init();
    fixture.write("a.py", "A = 1\n");
    fixture.commit("feat: start");
    fixture
}

#[test]
fn a_link_is_named_by_its_words_and_not_by_what_it_leads_to() {
    let outside = Fixture::new("asking_link_outside");
    outside.write("private", "one");
    let fixture = project("link");
    let link = fixture.root().join("data");
    symlink(outside.root().join("private"), &link).unwrap();
    let first = name(&fixture);
    outside.write("private", "two");
    assert_eq!(name(&fixture), first, "it read the file of somebody else");
    std::fs::remove_file(&link).unwrap();
    symlink("other", &link).unwrap();
    assert_ne!(name(&fixture), first);
}

#[test]
fn a_link_to_a_pipe_or_a_device_does_not_hold_up_the_run() {
    let fixture = project("pipe");
    let pipe = fixture.root().join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    symlink(&pipe, fixture.root().join("data")).unwrap();
    symlink("/dev/zero", fixture.root().join("zero")).unwrap();
    name(&fixture);
}

#[test]
fn each_edit_gives_another_name() {
    let fixture = project("edit");
    let mut names = std::collections::BTreeSet::new();
    let large = "#".repeat(Limits::FILE_BYTES + 1);
    for text in ["A = 2\n", "A = 3\n", "", &large, &(large.clone() + "#")] {
        fixture.write("a.py", text);
        assert!(names.insert(name(&fixture)), "{} bytes", text.len());
    }
    std::fs::remove_file(fixture.root().join("a.py")).unwrap();
    assert!(names.insert(name(&fixture)), "a file that is gone");
}
