//! Generations: how a kind is emptied while others read it.
//!
//! The one with the highest name counts. A run that still works with an older one writes where
//! nobody reads, so an emptied row cannot come back. No file says which one is the newest, so
//! none can be wrong.

use std::hash::{BuildHasher as _, RandomState};
use std::io;
use std::path::Path;

use super::folder::disk;
use super::{Kind, StoreFault, StoreFolder};

/// The generation of a kind that was never emptied. The name is fixed, so two first runs at once
/// write to the same one.
const FIRST: &str = "g00000001-00000000";
const LAST_NUMBER: u32 = 99_999_999;

/// The number in the name of a generation: `g`, eight digits, `-` and eight hex digits.
fn number(name: &str) -> Option<u32> {
    let (digits, random) = name.strip_prefix('g')?.split_once('-')?;
    let is_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    let right = digits.len() == 8
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && random.len() == 8
        && random.bytes().all(is_hex);
    if right { digits.parse().ok() } else { None }
}

/// The generations in the folder of a kind, oldest first.
pub(super) fn all(kind_folder: &Path) -> io::Result<Vec<String>> {
    let found = disk::list(kind_folder)?.into_iter();
    let folders = found.filter(|entry| entry.is_folder && number(&entry.name).is_some());
    Ok(folders.map(|entry| entry.name).collect())
}

/// The generation that counts, also when it is not there yet.
pub(super) fn newest(folder: &StoreFolder, kind: Kind) -> io::Result<String> {
    let last = match folder.find(&[&kind.folder()])? {
        Some(path) => all(&path)?.pop(),
        None => None,
    };
    Ok(last.unwrap_or_else(|| FIRST.to_owned()))
}

/// Starts the next generation of `kind` and then deletes the older ones.
pub(super) fn start_new(folder: &StoreFolder, kind: Kind) -> Result<(), StoreFault> {
    let place = folder.make(&[&kind.folder()])?;
    let old = all(&place)?;
    // Without a table there can still be a run that will write to the first one.
    let last = old.last().and_then(|name| number(name)).unwrap_or(1);
    let next = if last < LAST_NUMBER { last + 1 } else { 1 };
    // Two runs can do this at once. Then one of the two new ones counts, and both are empty.
    let random = RandomState::new().hash_one(next) & 0xffff_ffff;
    disk::make_folder(&place.join(format!("g{next:08}-{random:08x}")))?;
    for name in &old {
        // One that cannot be deleted now is dead all the same.
        drop(disk::remove_all(&place.join(name)));
    }
    let counts = newest(folder, kind)?;
    if old.contains(&counts) {
        let what = format!("{counts} is still there");
        return Err(io::Error::other(what).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn only_the_full_form_is_a_generation() {
        assert_eq!(number(FIRST), Some(1));
        assert_eq!(number("g99999999-0a1b2c3d"), Some(LAST_NUMBER));
        for name in [
            "",
            "g",
            "g1-00000000",
            "g00000001",
            "g+0000001-00000000",
            "g00000001-0000000G",
            "g00000001-0000000A",
            "h00000001-00000000",
            "g00000001-00000000.old",
        ] {
            assert_eq!(number(name), None, "{name}");
        }
    }

    #[test]
    fn after_the_last_number_it_starts_again() {
        let fixture = Fixture::new("store_last_number");
        let folder = StoreFolder::below(fixture.root());
        fixture.write(
            ".harness/store/v1/commits-1/g99999999-ffffffff/a/b.tab",
            "x",
        );
        start_new(&folder, Kind::Commits).unwrap();
        let newest = newest(&folder, Kind::Commits).unwrap();
        assert!(newest.starts_with("g00000001-"), "{newest}");
    }
}
