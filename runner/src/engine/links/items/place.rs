//! The `Place` type.

use super::super::super::facts::{
    FileRecord, ItemKind, NameFlags, NameId, NameUse, RowId, RowRef, SourceLanguage,
};
use super::lookup::Lookup;

/// A function, or the top of a file, with all that stands around it.
#[derive(Debug)]
pub(in crate::engine::links) struct Place<'a> {
    pub(in crate::engine::links) record: &'a FileRecord,
    /// The function. `None` at the top of the file.
    pub(in crate::engine::links) function: Option<u32>,
    /// The items around, from the function itself outwards, each with its row in
    /// `FileRecord::functions` when it is one. In Rust they end at the first module, because code
    /// in it sees nothing of the file around.
    around: Vec<(u32, Option<u32>)>,
    is_in_module: bool,
}

impl<'a> Place<'a> {
    pub(in crate::engine::links) fn top(record: &'a FileRecord) -> Self {
        Self {
            record,
            function: None,
            around: Vec::new(),
            is_in_module: false,
        }
    }

    /// Goes to another function of the same file.
    pub(in crate::engine::links) fn go_to(&mut self, lookup: &Lookup<'_>, function: Option<u32>) {
        if self.function == function {
            return;
        }
        self.function = function;
        self.around.clear();
        self.is_in_module = false;
        let own = function.and_then(|row| self.record.functions.get(row as usize));
        let mut next = own.map(|own| own.item);
        while let Some(row) = next {
            let Some(item) = self.record.items.get(row as usize) else {
                return;
            };
            let file = self.record.file;
            let inside = lookup.inside(RowRef { file, row });
            let is_function = item.kind == ItemKind::Function;
            self.around.push((row, inside.filter(|_| is_function)));
            if item.kind == ItemKind::Module && self.record.language == SourceLanguage::Rust {
                self.is_in_module = true;
                return;
            }
            // An item stands behind the one around it, so this ends.
            next = item.owner.map(RowId::row).filter(|&above| above < row);
        }
    }

    /// The function, or the top of the file.
    pub(in crate::engine::links) fn caller(&self) -> RowRef {
        let file = self.record.file;
        let top = RowRef::top(file);
        self.function.map_or(top, |row| RowRef { file, row })
    }

    /// The functions around, from the inside outwards, and the function itself first.
    fn functions(&self) -> impl Iterator<Item = Option<u32>> + '_ {
        let own = self.function.is_none().then_some(None);
        let around = self
            .around
            .iter()
            .filter(|(_, function)| function.is_some());
        own.into_iter().chain(around.map(|&(_, function)| function))
    }

    /// True when the function, or one around it, makes `name`.
    pub(in crate::engine::links) fn makes(&self, name: NameId) -> bool {
        let uses = &self.record.name_uses;
        self.functions().any(|function| {
            let own = NameUse::find(uses, function.map(RowId::new), name);
            own.is_some_and(|own| own.flags().has(NameFlags::MADE_HERE))
        })
    }

    /// How many items stand between the place and the function `owner` around it.
    pub(super) fn function_depth(&self, owner: Option<u32>) -> Option<usize> {
        let owner = owner?;
        let mut around = self.around.iter();
        around.position(|&(item, function)| item == owner && function.is_some())
    }

    /// True when a name that `owner` holds can be written here without a path.
    pub(super) fn sees(&self, owner: Option<u32>) -> bool {
        let Some(owner) = owner else {
            return !self.is_in_module;
        };
        let item = self.record.items.get(owner as usize);
        let holds = |kind: ItemKind| matches!(kind, ItemKind::Module | ItemKind::Function);
        // At the top of the file nobody knows which module of it the place is in.
        item.is_some_and(|item| holds(item.kind))
            && (self.function.is_none() || self.around.iter().any(|&(own, _)| own == owner))
    }

    /// The type whose method this function is.
    pub(in crate::engine::links) fn own_type(&self) -> Option<RowRef> {
        let &(row, _) = self.around.get(1)?;
        let item = self.record.items.get(row as usize)?;
        let file = self.record.file;
        (item.kind == ItemKind::Type).then_some(RowRef { file, row })
    }
}
