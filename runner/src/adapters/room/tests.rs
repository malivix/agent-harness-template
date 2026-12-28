//! A room leaves nothing behind.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::SystemTime;

use super::Room;
use crate::fixture::Fixture;

#[test]
fn a_room_goes_with_a_folder_that_nobody_may_enter() {
    let fixture = Fixture::new("a_room_goes_with_a_folder_that_nobody_may_enter");
    let room = Room::open(fixture.root()).unwrap();
    let closed = room.folder().join("closed");
    std::fs::create_dir_all(closed.join("inner")).unwrap();
    std::fs::write(closed.join("inner/file"), "text").unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    drop(room);
    assert_eq!(std::fs::read_dir(fixture.root()).unwrap().count(), 0);
}

/// Only a room whose run is gone goes: one with a lock that is held or young stays, and so does what
/// is no room.
#[test]
fn a_sweep_removes_only_what_killed_runs_left() {
    let fixture = Fixture::new("a_sweep_removes_only_what_killed_runs_left");
    let is_there = |folder: &Path| (folder.is_dir(), folder.with_extension("lock").is_file());
    let make_old = |folder: &Path| {
        let file = std::fs::File::options()
            .write(true)
            .open(folder.with_extension("lock"));
        let long_ago = SystemTime::now() - 2 * super::LONGEST;
        file.unwrap().set_modified(long_ago).unwrap();
    };
    let live = Room::open(fixture.root()).unwrap();
    make_old(live.folder());
    // A killed run drops nothing, and the system opens its lock.
    let killed = || {
        let mut room = std::mem::ManuallyDrop::new(Room::open(fixture.root()).unwrap());
        // Another test can start a program right now. Its child holds a copy of the open file for a
        // moment, so closing ours would not open the lock yet.
        room.lock.take().unwrap().unlock().unwrap();
        room.folder().to_path_buf()
    };
    let (young, dead) = (killed(), killed());
    make_old(&dead);
    let without_lock = fixture.root().join(format!("harness-{}", "0".repeat(32)));
    std::fs::create_dir(&without_lock).unwrap();
    fixture.write("mine/file", "text");
    fixture.write("mine.lock", "text");
    make_old(&fixture.root().join("mine"));
    Room::sweep(fixture.root());
    assert_eq!(is_there(&dead), (false, false));
    assert_eq!(is_there(live.folder()), (true, true));
    assert_eq!(is_there(&young), (true, true));
    assert_eq!(is_there(&without_lock), (true, false));
    assert_eq!(is_there(&fixture.root().join("mine")), (true, true));
    let folder = live.folder().to_path_buf();
    drop(live);
    assert_eq!(is_there(&folder), (false, false));
}
