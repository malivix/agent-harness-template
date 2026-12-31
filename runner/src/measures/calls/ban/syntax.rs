//! Written types and constructors. Calls themselves are already in the file record.
use super::{FileText, Notes, Reason};
use crate::engine::facts::{SourceLanguage, TokenSpan};
use crate::measures::marks::code::Code;

pub(super) const TYPE: u16 = 73;
pub(super) const SKIP: u16 = 74;

// Mark type ranges in one pass even when they overlap.
fn type_ranges(file: &FileText<'_>, len: usize) -> Vec<i32> {
    let tree = file.tree;
    let mut ranges = vec![0; len + 1];
    let mut mark = |span: TokenSpan| {
        ranges[span.first as usize] += 1;
        ranges[span.last as usize + 1] -= 1;
    };
    for span in tree
        .parameters
        .iter()
        .filter_map(|p| p.written)
        .chain(tree.functions.iter().filter_map(|f| f.result))
        .chain(tree.members.iter().filter_map(|m| m.written))
        .chain(tree.bases.iter().copied())
    {
        mark(span);
    }
    let mut depth = 0;
    for delta in &mut ranges {
        depth += *delta;
        *delta = depth;
    }
    ranges
}

fn start(code: &Code<'_>, i: u32) -> bool {
    code.is_name(i) || matches!(code.text(i), "crate" | "self" | "super")
}

fn annotation(code: &Code<'_>, i: u32, after: u32) -> bool {
    let prev = if i > 0 { code.text(i - 1) } else { "" };
    if matches!(prev, ":" | "->" | "extends" | "implements" | "new") {
        return true;
    }
    match code.file.language {
        SourceLanguage::Go => {
            matches!(code.text(after), "{")
                || prev == "*" && i >= 3 && code.text(i - 3) == "var"
                || i > 0 && code.is_name(i - 1) && code.line(i - 1) == code.line(i)
        }
        SourceLanguage::Rust => prev == "as" || code.text(after) == "{",
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            prev == "as" && i > 1 && code.text(i - 2) != "import"
        }
        SourceLanguage::Python => false,
    }
}

pub(in crate::measures::calls) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let code = Code::new(file);
    let ranges = type_ranges(file, code.len() as usize);
    let mut imported = vec![false; code.len() as usize];
    for item in &file.tree.import_names {
        imported[item.here.unwrap_or(item.name) as usize] = true;
    }
    for (row, call) in (0u32..).zip(&file.tree.calls) {
        if call
            .callee
            .of(&file.tree.segments)
            .first()
            .is_some_and(|&i| code.is_test(i))
        {
            notes.add(SKIP, row, None, 0)?;
        }
    }
    let sep = super::separator(file.language);
    // A local annotation can contain several written types, such as Option<Result<T, E>>.
    let mut in_annotation = false;
    let mut i = 0;
    while i < code.len() {
        // The entire right side of a type alias is a type, including element types.
        if code.text(i) == "=" {
            in_annotation =
                i >= 2 && (code.text(i - 2) == "type" || code.text(i - 1) == "TypeAlias");
        } else if matches!(code.text(i), ";" | "{" | "}")
            || code.kind(i) == crate::engine::facts::TokenKind::LineEnd
        {
            in_annotation = false;
        }
        if !start(&code, i) || code.is_test(i) || imported[i as usize] {
            i += 1;
            continue;
        }
        let first = i;
        i += 1;
        while code.text(i) == sep && code.is_name(i + 1) {
            i += 2;
        }
        if annotation(&code, first, i) && matches!(code.text(i), "<" | "[") {
            in_annotation = true;
        }
        if !in_annotation && ranges[first as usize] == 0 && !annotation(&code, first, i) {
            continue;
        }
        let mut path = code.text(first).to_owned();
        for j in (first + 2..i).step_by(2) {
            path.push_str(sep);
            path.push_str(code.text(j));
        }
        notes.add(TYPE, code.line(first), Some(&path), 0)?;
    }
    Ok(())
}
