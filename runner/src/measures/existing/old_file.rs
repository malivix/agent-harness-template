//! The `OldFile` type.

use std::path::Path;

use super::{file_at, text};
use crate::engine::answer::{BaseMatch, Gap};
use crate::engine::facts::{SideSet, SourceFile};
use crate::measures::View;

/// The version of a file at one merge base.
pub(super) enum OldFile<'a> {
    None,
    There(&'a Path, Vec<u8>),
    Unread(Gap),
}

impl<'a> OldFile<'a> {
    /// The versions of `path` at all merge bases, also under the name that it had before the
    /// change. None without a base.
    pub(super) fn all(view: &View<'a>, path: &Path) -> Vec<Self> {
        let change = &view.sources().change;
        let mut files = change.files.iter();
        let changed = files.find(|file| &*file.path == path);
        let old_path = changed.and_then(|file| file.old_path.as_deref());
        let of_base = |position| {
            let side = SideSet::base(position);
            let file = [Some(path), old_path];
            let file = file
                .into_iter()
                .flatten()
                .find_map(|name| file_at(view, name, side));
            file.map_or(Self::None, |file: &'a SourceFile| {
                text(view, file).map_or_else(Self::Unread, |text| Self::There(&file.path, text))
            })
        };
        let count = change.bases.as_ref().map_or(0, Vec::len);
        (0..count).map(of_base).collect()
    }

    /// Whether that version has what `holds` looks for in its path and text.
    pub(super) fn has(&self, holds: impl Fn(&Path, &[u8]) -> bool) -> BaseMatch {
        match self {
            Self::There(path, text) if holds(path, text) => BaseMatch::There,
            Self::None | Self::There(..) => BaseMatch::NotThere,
            Self::Unread(gap) => BaseMatch::NotKnown(gap.clone()),
        }
    }
}
