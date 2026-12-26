//! The `Methods` type.

use super::super::super::Project;
use super::super::super::answer::Reason;
use super::super::super::facts::{FunctionFlags, ItemKind, NameId, RowRef, SourceLanguage};
use super::super::items::lookup::{Lookup, is_script};
use super::super::items::meaning::Meaning;

/// How many methods with one name and one name of a type are looked at.
const MOST: usize = 32;

/// The name of the type, that of the method, and the item.
type Row = (NameId, NameId, RowRef);

/// Methods by the name of their type. The blocks of one type can stand in several files.
pub(super) struct Methods {
    /// Sorted.
    rows: Vec<Row>,
}

impl Methods {
    pub(super) fn new(project: &Project) -> Self {
        let mut rows = Vec::new();
        for record in project.records() {
            let file = record.file;
            for function in &record.functions {
                let row = function.item;
                let owner = function.owner.and_then(|owner| {
                    let own = record.items.get(owner.index())?;
                    (own.kind == ItemKind::Type).then_some(own.name)
                });
                if let Some(owner) = owner {
                    rows.push((owner, function.name, RowRef { file, row }));
                }
            }
        }
        rows.sort_unstable();
        Self { rows }
    }

    /// Puts the methods `name` of the type `of` into `into`, or the type itself when the name is
    /// one of its variants.
    ///
    /// `of` is a type or a block of methods. In Python and in scripts all methods stand in the
    /// body of the type. In Rust and Go they are found by the name of the type, and another type
    /// with that name makes them a doubt.
    pub(super) fn find(
        &self,
        lookup: &Lookup<'_>,
        of: RowRef,
        name: NameId,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        into.clear();
        into.open = Some(name);
        let (Some(record), Some(owner)) = (lookup.project.record(of.file), lookup.item(of)) else {
            return Ok(());
        };
        let Some(own) = self.named(lookup, (owner.name, name))? else {
            return Ok(());
        };
        for &(_, _, row) in own {
            if is_method_of(lookup, record.language, of, row)? {
                into.add(row);
            }
        }
        // In Rust the block of another file or module can be for another type with this name.
        into.is_doubtful = record.language == SourceLanguage::Rust
            && (into.items.iter().any(|row| row.file != of.file)
                && lookup.declarations.of(owner.name.number()).len() > 1
                || lookup.declares_twice(of.file, owner.name)?);
        if into.items.is_empty() && lookup.has_variant(of, name) {
            into.add(of);
        }
        if !into.items.is_empty() {
            into.open = None;
        }
        Ok(())
    }

    /// Puts the methods with the name of a type and their own name into `into`, for a type that
    /// the project does not declare.
    pub(super) fn of_name(
        &self,
        lookup: &Lookup<'_>,
        key: (NameId, NameId),
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        into.clear();
        into.is_doubtful = true;
        for &(_, _, row) in self.named(lookup, key)?.unwrap_or_default() {
            into.add(row);
        }
        Ok(())
    }

    /// The methods with the name of a type and their own name. `None` for too many.
    fn named(&self, lookup: &Lookup<'_>, key: (NameId, NameId)) -> Result<Option<&[Row]>, Reason> {
        let start = self.rows.partition_point(|row| (row.0, row.1) < key);
        let own = self.rows[start..].iter().take(MOST + 1);
        let count = own.take_while(|row| (row.0, row.1) == key).count();
        lookup.draw(1 + count)?;
        Ok((count <= MOST).then(|| &self.rows[start..start + count]))
    }
}

/// True when the method `row` belongs to the type `of`, whose name is right.
fn is_method_of(
    lookup: &Lookup<'_>,
    language: SourceLanguage,
    of: RowRef,
    row: RowRef,
) -> Result<bool, Reason> {
    let owner = || lookup.item(row).and_then(|item| item.owner);
    Ok(match language {
        SourceLanguage::Go => lookup.is_same_scope(row.file, of.file),
        SourceLanguage::Rust if row.file == of.file => true,
        // A file that declares a type with this name means that one.
        SourceLanguage::Rust => {
            let other = lookup.project.record(row.file);
            let name = lookup.item(of).map(|own| own.name);
            other.is_some_and(|other| other.language == language)
                && match name {
                    Some(name) => !lookup.declares(row.file, name)?,
                    None => false,
                }
        }
        SourceLanguage::Python
        | SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript => {
            row.file == of.file && owner().is_some_and(|owner| owner.row() == of.row)
        }
    })
}

/// Leaves out what cannot be called. In TypeScript a function has a row for each of its written
/// forms, and a type can have the name of a value.
pub(super) fn keep_callable(lookup: &Lookup<'_>, language: SourceLanguage, meaning: &mut Meaning) {
    if meaning.items.len() < 2 || !is_script(language) {
        return;
    }
    let is_callable =
        |row: &RowRef| !lookup.has_flag(*row, FunctionFlags::NO_BODY) && !lookup.is_only_type(*row);
    if meaning.items.iter().any(is_callable) {
        meaning.items.retain(is_callable);
    }
}
