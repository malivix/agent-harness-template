//! Facts which do not survive in the language-neutral signature.
//! Item, parameter and member numbers have the same order in the record.

use crate::engine::answer::Reason;
use crate::engine::facts::{FileRecord, FileText, NameId, Operator, SourceLanguage, TypeForm};
use crate::engine::{Notes, Work};
use crate::measures::UnitName;
use crate::measures::marks::code::Code;
use std::collections::{BTreeMap, HashMap};

const FIELD: u16 = 6;
const SLASH: u16 = 7;
const STAR: u16 = 8;

pub(in crate::measures::names) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let code = Code::new(file);
    if file.language == SourceLanguage::Python {
        for function in &file.tree.functions {
            let start = function.name + 1;
            let open = if code.is(start, Operator::BracketOpen) {
                code.close(start) + 1
            } else {
                start
            };
            if code.is(open, Operator::ParenOpen) {
                python(&code, function.item, open, notes)?;
            }
        }
        return Ok(());
    }
    for kind in &file.tree.types {
        for row in kind.members.numbers() {
            let field = file
                .tree
                .members
                .get(row as usize)
                .ok_or(Reason::PartUnread)?;
            let pos = field.name;
            let word = |n| pos.checked_sub(n).map_or("", |i| code.text(i));
            let (public, optional, readonly) = match file.language {
                SourceLanguage::Rust => (
                    kind.form == TypeForm::Choice || word(1) == "pub",
                    false,
                    false,
                ),
                SourceLanguage::Go => {
                    (code.text(pos).starts_with(char::is_uppercase), false, false)
                }
                SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => {
                    let hidden = matches!(word(1), "private" | "protected" | "#")
                        || (word(1) == "readonly" && matches!(word(2), "private" | "protected"));
                    (!hidden, code.text(pos + 1) == "?", word(1) == "readonly")
                }
                SourceLanguage::Python => continue,
            };
            if public {
                notes.add(
                    FIELD,
                    row,
                    None,
                    i64::from(optional) + 2 * i64::from(readonly),
                )?;
            }
        }
    }
    Ok(())
}

/// Walk only the outer argument list. A default or annotation can
/// contain other argument lists, separators and string literals.
fn python(code: &Code<'_>, item: u32, open: u32, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let end = code.close(open);
    let mut at = open + 1;
    let mut count = 0;
    let mut saw_star = false;
    while at < end {
        if code.is(at, Operator::Slash) {
            notes.add(SLASH, item, None, count)?;
        } else {
            if !saw_star && (code.is(at, Operator::Star) || code.is(at, Operator::Power)) {
                saw_star = true;
                notes.add(STAR, item, None, count)?;
            }
            count += 1;
        }
        while at < end && !code.is(at, Operator::Comma) {
            at = code.close(at) + 1;
        }
        at += 1;
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Surface {
    pub(super) positional: usize,
    pub(super) keyword: Option<usize>,
    pub(super) fields: BTreeMap<NameId, (Option<NameId>, i64)>,
}

pub(super) fn read(record: &FileRecord, work: &Work) -> Result<HashMap<u32, Surface>, Reason> {
    let mut extra = HashMap::<u32, Surface>::new();
    let mut public = HashMap::new();
    for note in record.notes_of(UnitName("names")) {
        work.draw(1)?;
        match note.kind {
            SLASH => {
                extra.entry(note.line).or_default().positional =
                    usize::try_from(note.value).map_err(|_negative| Reason::UnknownForm)?;
            }
            STAR => {
                extra.entry(note.line).or_default().keyword =
                    Some(usize::try_from(note.value).map_err(|_negative| Reason::UnknownForm)?);
            }
            FIELD => {
                public.insert(note.line, note.value);
            }
            _ => {}
        }
    }
    for ty in &record.types {
        for row in ty.members.numbers() {
            work.draw(1)?;
            if let Some(&flags) = public.get(&row) {
                let m = record.members.get(row as usize).ok_or(Reason::PartUnread)?;
                extra
                    .entry(ty.item)
                    .or_default()
                    .fields
                    .insert(m.name, (m.written, flags));
            }
        }
    }
    Ok(extra)
}
