//! A room leaves nothing behind.

use std::os::unix::fs::PermissionsExt;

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
