//! Which module inside of a Rust file an item or an import stands in.

use super::super::super::facts::{FileRecord, Import, ItemKind, RowId};

/// The file itself, outside of every module in it.
pub(super) const TOP: u32 = u32::MAX;

/// The nearest module from `owner` outwards, as a row of `FileRecord::items`.
pub(super) fn around(record: &FileRecord, owner: Option<u32>) -> u32 {
    let mut next = owner;
    while let Some(row) = next {
        let Some(item) = record.items.get(row as usize) else {
            return TOP;
        };
        if item.kind == ItemKind::Module {
            return row;
        }
        // Items around an item come before it. A damaged row must not turn this into a circle.
        next = item.owner.map(RowId::row).filter(|&before| before < row);
    }
    TOP
}

/// The nearest module around an import.
pub(super) fn of_import(record: &FileRecord, import: &Import) -> u32 {
    around(record, import.owner.map(RowId::row))
}
