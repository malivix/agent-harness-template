//! The first build in a room starts with what the project has already built from packages outside of
//! it. Those of the project itself would be of no use: their path is another one.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::commands::workon::build_output::{can_clone, clone_into, entries, profiles};
use crate::mutants::Room;

/// Clones from the build folder `from` to that of `room` what is not of the packages `own`. It does so
/// only for an empty folder and where a clone costs no room, and a fault only makes the build longer.
pub(super) fn take(from: &Path, room: &Room, own: &BTreeSet<String>) {
    let to = room.build();
    if to.join("debug").exists() || !from.is_dir() || !can_clone(from) {
        return;
    }
    let own: BTreeSet<String> = own.iter().map(|name| name.replace('-', "_")).collect();
    let debug = profiles(from);
    let Some(debug) = debug.iter().find(|folder| folder.ends_with("debug")) else {
        return;
    };
    let outside = |path: &PathBuf| !own.contains(&package(path));
    for folder in ["build", "deps", ".fingerprint"] {
        let kept = entries(&debug.join(folder)).into_iter().filter(outside);
        let kept: Vec<PathBuf> = kept.collect();
        let to = to.join("debug").join(folder);
        // `cp` follows a link that a program has left there.
        if room.folder_at(&to).is_err() {
            return;
        }
        // An argument list has a limit.
        for part in kept.chunks(1_000) {
            let _slower = clone_into(&to, part.to_vec());
        }
    }
}

/// The package that a file or folder of Cargo is about: `libserde_json-0a1b.rlib`, `serde_json-0a1b`,
/// or `serde_json`, with `_` for `-`.
fn package(path: &Path) -> String {
    let name = path.file_name().and_then(OsStr::to_str).unwrap_or_default();
    let is_library = name.starts_with("lib") && path.extension().is_some();
    let name = name.split('.').next().unwrap_or(name);
    let name = if is_library { &name[3..] } else { name };
    let is_hash = |text: &str| text.len() == 16 && text.bytes().all(|own| own.is_ascii_hexdigit());
    let name = match name.rsplit_once('-') {
        Some((start, end)) if is_hash(end) => start,
        _ => name,
    };
    name.replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_of_a_file_is_known() {
        let of = |name: &str| package(Path::new(name));
        assert_eq!(of("deps/libserde_json-0123456789abcdef.rlib"), "serde_json");
        assert_eq!(of("deps/serde_json-0123456789abcdef.d"), "serde_json");
        assert_eq!(
            of(".fingerprint/cargo-platform-0123456789abcdef"),
            "cargo_platform"
        );
        assert_eq!(of("build/cargo-platform"), "cargo_platform");
        assert_eq!(of("build/libc"), "libc");
    }
}
