//! The row `literals-and-clumps`: a new text that is the value of a constant which stands already.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::super::changed::changed;
use super::super::{Answers, MeasureId, View};
use super::code::Code;
use super::seen::{self, Seen};
use super::{CONSTANT, NAME, REPEAT, ROWS};
use crate::engine::answer::Reason;
use crate::engine::facts::{
    FileRecord, FileText, ItemKind, NameId, Operator, PathClass, SideSet, TokenKind,
};
use crate::engine::{Family, Notes};
use crate::measures::unread::Unread;

/// The fewest letters of a text that is an idea of its own.
const LETTERS: usize = 12;

/// Its file and the row of its item.
type Constant<'a> = (&'a FileRecord, i64);

/// Notes the text of each constant, with the row of its item.
pub(super) fn note_constants(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let code = Code::new(file);
    let items = (0_i64..).zip(&file.tree.items);
    for (row, item) in items.filter(|(_, item)| item.kind == ItemKind::Constant) {
        // A type can stand before the sign: `const A: &str = "a"`.
        let next = item.name + 1..item.name + 8;
        let sign = next
            .into_iter()
            .find(|&token| code.is(token, Operator::Equal));
        let Some(value) = sign.map(|equal| equal + 1) else {
            continue;
        };
        let letters = code
            .text(value)
            .chars()
            .filter(|letter| letter.is_alphabetic());
        let is_whole = value >= item.span.last
            || code.is(value + 1, Operator::Semicolon)
            || code.file.tokens.is_after_break(value + 1);
        if code.kind(value) == TokenKind::Text && letters.count() >= LETTERS && is_whole {
            notes.add(CONSTANT, code.line(value), Some(code.text(value)), row)?;
        }
    }
    Ok(())
}

pub(super) fn run(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let head = view.head();
    let row = ROWS[usize::from(REPEAT)];
    if !out.is_due(row) {
        return Ok(());
    }
    // The one constant with a text, or none when there are several. TypeScript and JavaScript use
    // each other's.
    let mut constants: HashMap<(Family, &str), Option<Constant<'_>>> = HashMap::new();
    for (id, file) in view.sources().numbered() {
        // A product does not use what belongs to its tests or to somebody else.
        let is_own = file.class.may_get_finding() && file.class != PathClass::Test;
        if !is_own || !file.side.has(SideSet::HEAD) || file.language.is_none() {
            continue;
        }
        let Some(record) = head.record(id) else {
            continue;
        };
        for (_, text, item) in noted(record) {
            let entry = constants.entry((Family::of(record.language), plain(head.name(text))));
            entry
                .and_modify(|known| *known = None)
                .or_insert(Some((record, item)));
        }
    }
    name_hidden(view, row, out)?;
    let find = |record: &FileRecord, text: NameId| {
        let text = plain(head.name(text));
        constants
            .get(&(Family::of(record.language), text))
            .copied()
            .flatten()
    };
    let texts = |record: &FileRecord| {
        // A test writes the value out on purpose, so that it notices when the constant changes.
        let file = view.sources().file(record.file);
        if file.is_none_or(|file| file.class == PathClass::Test) {
            return Vec::new();
        }
        // The text of the constant itself is no use of it, at a base too.
        let places: HashSet<_> = noted(record).map(|(line, text, _)| (line, text)).collect();
        let own = record.literals.iter().filter(|own| {
            !places.contains(&(own.line, own.text)) && find(record, own.text).is_some()
        });
        let seen = own.map(|own| Seen {
            row: REPEAT,
            line: own.line,
            name: own.text,
            kind: None,
        });
        seen.collect()
    };
    let words = |one: &Seen| {
        let constant = Family::ALL.iter().find_map(|&own| {
            constants
                .get(&(own, plain(head.name(one.name))))
                .copied()
                .flatten()
        });
        let name = constant.and_then(|(record, at)| {
            let item = record.items.get(usize::try_from(at).ok()?)?;
            let path = &view.sources().file(record.file)?.path;
            Some(format!(
                "{} in {}",
                head.name(item.name),
                crate::walk::path_text(path)
            ))
        });
        format!(
            "{} is the constant {}",
            head.name(one.name),
            name.unwrap_or_default()
        )
    };
    seen::report(view, ROWS, &texts, &words, out)
}

/// Names each part that was not read and that may hold a constant for a text of the change.
fn name_hidden(view: &View<'_>, row: MeasureId, out: &mut Answers<'_>) -> Result<(), Reason> {
    let head = view.head();
    let unread = Unread::of(view, (head, SideSet::HEAD), |file| {
        file.class.may_get_finding() && file.class != PathClass::Test
    })?;
    if unread.is_empty() {
        return Ok(());
    }
    let own = changed(view, head).filter(|(file, _)| file.class != PathClass::Test);
    let texts = own.flat_map(|(_, record)| record.literals.iter().map(|literal| literal.text));
    let texts: BTreeSet<&str> = texts.map(|text| plain(head.name(text))).collect();
    let is_long =
        |text: &&&str| text.chars().filter(|sign| sign.is_alphabetic()).count() >= LETTERS;
    let texts: Vec<&str> = texts.iter().filter(is_long).copied().collect();
    for part in unread {
        view.work()
            .draw(part.size().saturating_mul(1 + texts.len() as u64) / 8)?;
        if texts.iter().any(|text| part.may_name(text)) {
            out.unknown(row, part.gap);
        }
    }
    Ok(())
}

/// The line, the text and the item of each constant of a file.
fn noted(record: &FileRecord) -> impl Iterator<Item = (u32, NameId, i64)> {
    let own = record.notes_of(NAME).iter();
    let own = own.filter(|note| note.kind == CONSTANT);
    own.filter_map(|note| Some((note.line, note.name?, note.value)))
}

/// A text without its quotes, which can have two forms.
fn plain(text: &str) -> &str {
    let inside = |quote| text.strip_prefix(quote)?.strip_suffix(quote);
    let mut quotes = ['"', '\'', '`'].into_iter();
    quotes.find_map(inside).unwrap_or(text)
}
