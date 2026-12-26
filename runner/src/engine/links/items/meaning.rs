//! The `Meaning` type.

use super::super::super::facts::{FileId, NameId, RowRef};

/// All that a name can stand for at one place.
#[derive(Debug, Default)]
pub(in crate::engine::links) struct Meaning {
    /// Items of the project, each once.
    pub(in crate::engine::links) items: Vec<RowRef>,
    /// The file of a module that it names.
    pub(in crate::engine::links) module: Option<FileId>,
    /// The module is what the whole path before the last name stands for.
    pub(in crate::engine::links) is_whole_path: bool,
    /// The path of a package that brings it.
    pub(in crate::engine::links) outside: Option<NameId>,
    /// It can also be any item with this name, wherever that stands.
    pub(in crate::engine::links) open: Option<NameId>,
    /// Not even one item alone is certain.
    pub(in crate::engine::links) is_doubtful: bool,
}

impl Meaning {
    pub(in crate::engine::links) fn clear(&mut self) {
        self.items.clear();
        *self = Self {
            items: std::mem::take(&mut self.items),
            ..Self::default()
        };
    }

    pub(super) fn is_empty(&self) -> bool {
        self.items.is_empty()
            && self.module.is_none()
            && self.outside.is_none()
            && self.open.is_none()
    }

    /// Changes when it stands for something more.
    pub(super) fn state(&self) -> (usize, [Option<NameId>; 2], Option<FileId>) {
        (self.items.len(), [self.outside, self.open], self.module)
    }

    pub(in crate::engine::links) fn add(&mut self, item: RowRef) {
        if !self.items.contains(&item) {
            self.items.push(item);
        }
    }

    pub(super) fn add_module(&mut self, file: FileId) {
        // Two modules with one name, as in `try` and `except` of Python.
        self.is_doubtful |= self.module.is_some_and(|own| own != file);
        self.module = Some(file);
    }

    /// True when it stands for the module `file` and for nothing else.
    pub(super) fn is_only(&self, file: FileId) -> bool {
        self.module == Some(file)
            && self.items.is_empty()
            && self.outside.is_none()
            && self.open.is_none()
    }

    /// The only thing that it can stand for, when that is an item.
    pub(in crate::engine::links) fn certain(&self) -> Option<RowRef> {
        let is_alone = !self.is_doubtful
            && self.module.is_none()
            && self.outside.is_none()
            && self.open.is_none();
        match *self.items {
            [item] if is_alone => Some(item),
            _ => None,
        }
    }
}
