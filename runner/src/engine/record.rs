//! From the tree of a file to the record that stays.

use super::answer::Reason;
use super::facts::{FileRecord, FileText, FunctionFlags};
use super::names::{Texts, TokenMarks};
use super::project::copy_windows::copy_marks;
use super::project::file_gaps::file_gaps;
use super::project::outline::Outline;
use super::project::own_tokens::own_tokens;
use super::project::path_counts::path_counts;
use super::project::rows::RowMaker;
use super::project::token_facts::TokenFacts;
use super::project::tree_counts::add_tree_counts;
use super::{NameTable, Notes};
use crate::measures::Unit;

/// Makes the record of `file` and lets `units` write their notes.
///
/// - `name_uses` leaves out the places that declare a name: those of items, functions, members and
///   imports. Each has a row of its own, and counted as a use it would hide that nobody else uses
///   the name.
/// - The numbers of names are those of `names`. [`read()`](super::read()) gives them again when all
///   files are done.
///
/// # Errors
///
/// As [`NameTable::add`], [`Reason::OutOfFuel`] when the parts of the tree lie inside each other
/// too often, or the error of a unit.
pub fn record(
    file: &FileText<'_>,
    names: &mut NameTable,
    units: &[&dyn Unit],
) -> Result<FileRecord, Reason> {
    let mut texts = Texts::new(file, names);
    let mut made = unsorted_record(file, &mut texts, units)?;
    made.name_uses.sort_unstable();
    Ok(made)
}

/// As [`record`], but the names of a function stand in the order of the text. Who gives the names
/// other numbers must sort them anyway.
pub(super) fn unsorted_record(
    file: &FileText<'_>,
    texts: &mut Texts<'_>,
    units: &[&dyn Unit],
) -> Result<FileRecord, Reason> {
    let mut made = FileRecord::empty(file.id, file.language);
    let facts = TokenFacts::new(file.text, file.tokens);
    made.lines = facts.lines;
    made.tokens = u32::try_from(facts.number.len()).unwrap_or(u32::MAX);
    let outline = Outline::new(&file.tree.functions, made.tokens);
    let marks = TokenMarks::new(file);
    let mut own = own_tokens(texts, file, &facts, &outline, &marks)?;
    made.name_uses = own.uses.into();
    made.text_uses = own.text_uses.into();
    add_tree_counts(file, &outline, &mut own.counts);
    let paths = path_counts(file.language, file.tokens, file.tree);
    let (gaps, unread) = file_gaps(file, &facts, &outline);
    made.gaps = gaps.into();
    let mut rows = RowMaker {
        file,
        facts: &facts,
        marks: &marks,
        texts,
    };
    rows.fill(&mut made)?;
    let mut functions = Vec::with_capacity(file.tree.functions.len());
    let bodies = own.counts.into_iter().zip(own.bodies);
    for ((row, mark), (mut counts, body)) in (0..).zip(&file.tree.functions).zip(bodies) {
        let found = paths.binary_search_by_key(&mark.node.0, |&(node, _)| node);
        counts.paths = found.map_or(1, |index| paths[index].1);
        let mut flags = FunctionFlags::default();
        if unread.binary_search(&row).is_ok() {
            flags = FunctionFlags::UNREAD_PART;
        }
        functions.push(rows.function(mark, body, counts, flags)?);
    }
    made.functions = functions.into();
    made.copy_marks = copy_marks(&facts).into();
    let mut notes = Vec::new();
    for unit in units {
        unit.read(
            file,
            &mut Notes::new(unit.name(), texts.table(), &mut notes),
        )?;
    }
    made.notes = notes.into();
    Ok(made)
}
