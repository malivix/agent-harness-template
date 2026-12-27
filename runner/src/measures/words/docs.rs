//! The comments of a file: which one belongs to which function, and what they name.

use std::collections::HashSet;

use super::super::comment::Comment;
use super::units::names_a_unit;
use super::{CODE, PARAMETER, TOLD, TOLD_MEMBER};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::{FileText, Operator, SourceLanguage, TokenKind};

/// The texts for people in a file, each with its first line: its comments, and in Python the
/// texts that stand as a statement.
pub(super) fn texts<'a>(file: &FileText<'a>) -> Vec<(u32, &'a str)> {
    let remarks = Comment::all(file).into_iter();
    let mut all: Vec<(u32, &str)> = remarks.map(|own| (own.first, own.text)).collect();
    if file.language == SourceLanguage::Python {
        let kinds = &file.tokens.kind;
        let mut lines = file.tokens.line_reader();
        for (token, start) in (0_u32..).zip(&file.tokens.start) {
            let kind = |at: u32| kinds.get(at as usize);
            let is_statement = token.checked_sub(1).is_none_or(|before| {
                use TokenKind::{Dedent, Indent, LineEnd};
                matches!(kind(before), Some(LineEnd | Indent | Dedent))
            });
            let line = lines.at(*start);
            if is_statement && kind(token) == Some(&TokenKind::Text) {
                all.push((line, inside(file, token)));
            }
        }
    }
    all
}

/// The inside of a text of Python.
fn inside<'a>(file: &FileText<'a>, token: u32) -> &'a str {
    let text = std::str::from_utf8(file.tokens.text(token, file.text)).unwrap_or_default();
    text.trim_start_matches(|sign: char| sign.is_ascii_alphabetic())
        .trim_matches(['"', '\''])
}

fn line_start(file: &FileText<'_>, line: u32) -> Option<usize> {
    let start = file
        .tokens
        .line_starts
        .get((line as usize).checked_sub(1)?)?;
    Some(*start as usize)
}

/// Writes down what the comments of the functions name, and what has its unit in a comment.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let remarks = Comment::all(file);
    let types = note_members(file, &remarks, notes)?;
    // Each comment belongs to one function at most, and each line above one is looked at once.
    let (mut taken, mut floor) = (0, 0);
    let mut made = HashSet::new();
    for (row, mark) in (0_i64..).zip(&file.tree.functions) {
        let line = line_at(file, mark.span.first);
        let own = above(file, &remarks[taken..], floor, line);
        let mut doc = Vec::new();
        for remark in &remarks[taken..][own.clone()] {
            let lines = (remark.first..).zip(remark.text.lines());
            doc.extend(lines.map(|(at, text)| (at, text.trim_start_matches(is_mark))));
        }
        taken += own.end;
        floor = line.max(floor);
        if file.language == SourceLanguage::Go
            && let Some((first, text)) = doc.first()
            && let Some(name) = text.split_whitespace().next().filter(|word| is_name(word))
        {
            // The comment of a function in Go starts with its name.
            notes.add(CODE, *first, Some(name), row)?;
        }
        let item = file.tree.items.get(mark.item as usize);
        let head_end = item.map_or(mark.span.last, |item| item.signature.last) + 1;
        doc.extend(docstring(file, head_end));
        let is_made_here = matches!(
            file.tokens.text(mark.name, file.text),
            b"__init__" | b"constructor"
        );
        let is_told = doc.iter().any(|(_, text)| names_a_unit(text))
            || between(file, &remarks, (mark.span.first, head_end)).any(|inner| names_a_unit(inner.text))
            // The comment of a class speaks of what makes one.
            || is_made_here && mark.owner.is_some_and(|owner| types.contains(&owner));
        if is_told {
            notes.add(TOLD, line, None, row)?;
        }
        note_doc(&doc, row, notes)?;
        // A class of Python lists what its `__init__` takes.
        if is_made_here
            && let Some(owner) = mark.owner.filter(|owner| made.insert(*owner))
            && let Some(class) = file.tree.items.get(owner as usize)
        {
            let lines = docstring(file, class.signature.last + 1);
            note_parameters(&lines, row, notes)?;
        }
    }
    Ok(())
}

/// The parts of a line between its backticks: text and code in turn. Several backticks in a row
/// are one mark, as documents of Python have it.
pub(super) fn parts(line: &str) -> impl Iterator<Item = &str> {
    let all = line.split('`').enumerate();
    let parts = all.filter(|(at, part)| *at == 0 || !part.is_empty());
    parts.map(|(_, part)| part)
}

/// A sign that starts a line of a comment and is no text.
pub(super) fn is_mark(sign: char) -> bool {
    sign.is_whitespace() || "/*#!".contains(sign)
}

fn line_at(file: &FileText<'_>, token: u32) -> u32 {
    let start = file.tokens.start.get(token as usize);
    file.tokens.line_of(start.copied().unwrap_or(0))
}

/// The comments from one token up to another one.
fn between<'r, 'a>(
    file: &FileText<'_>,
    remarks: &'r [Comment<'a>],
    (first, end): (u32, u32),
) -> impl Iterator<Item = &'r Comment<'a>> {
    let start = |token: u32| file.tokens.start.get(token as usize).copied();
    let (from, to) = (start(first).unwrap_or(0), start(end).unwrap_or(0));
    let skipped = remarks.partition_point(|own| own.start < from);
    let rest = remarks[skipped..].iter();
    rest.take_while(move |own| own.start < to)
}

/// The comments right above `line` as a part of `remarks`. Attributes and decorators can stand
/// between them. Nothing above `floor` is looked at.
fn above(
    file: &FileText<'_>,
    remarks: &[Comment<'_>],
    floor: u32,
    line: u32,
) -> std::ops::Range<usize> {
    let end = remarks.partition_point(|own| own.last() < line);
    let mut start = end;
    let mut top = line;
    while top > floor.saturating_add(1) {
        let next = start.checked_sub(1).and_then(|at| remarks.get(at));
        // One beside an attribute belongs to it, and the search goes on above.
        if let Some(own) = next
            && (own.first >= top || (own.is_alone && own.last() + 1 == top))
        {
            start -= 1;
            top = own.first.min(top);
        } else if let Some(first) = mark_above(file, top) {
            top = first;
        } else {
            break;
        }
    }
    start..end
}

/// The first line of the attribute or decorator that ends right above the line `top`.
fn mark_above(file: &FileText<'_>, top: u32) -> Option<u32> {
    let tokens = file.tokens;
    let start = line_start(file, top)?;
    let mut at = tokens.start.partition_point(|&own| (own as usize) < start);
    at = at.checked_sub(1)?;
    while matches!(
        tokens.kind.get(at)?,
        TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent
    ) {
        at = at.checked_sub(1)?;
    }
    if tokens.line_of(*tokens.start.get(at)?) + 1 != top {
        return None;
    }
    let is = |token: usize, operator: Operator| {
        tokens.kind.get(token) == Some(&TokenKind::Operator)
            && tokens.value.get(token) == Some(&operator.code())
    };
    if file.language == SourceLanguage::Rust {
        let open = *tokens
            .mate
            .get(at)
            .filter(|_| is(at, Operator::BracketClose))?;
        let first = open.checked_sub(1)?;
        return is(first as usize, Operator::Hash).then(|| line_at(file, first));
    }
    // `@a.b(c)`: names and dots on one line, and brackets that can be longer.
    loop {
        if is(at, Operator::At) {
            return Some(tokens.line_of(*tokens.start.get(at)?));
        }
        let is_bracket = is(at, Operator::ParenClose) || is(at, Operator::BracketClose);
        let is_part = tokens.kind.get(at) == Some(&TokenKind::Name) || is(at, Operator::Dot);
        if is_bracket {
            at = *tokens.mate.get(at)? as usize;
        } else if !is_part || tokens.is_after_break(u32::try_from(at).ok()?) {
            return None;
        }
        at = at.checked_sub(1)?;
    }
}

/// The lines of the text at the start of a function or class of Python, whose head ends before the
/// token `after`.
fn docstring<'a>(file: &FileText<'a>, after: u32) -> Vec<(u32, &'a str)> {
    if file.language != SourceLanguage::Python {
        return Vec::new();
    }
    let kind = |token: u32| file.tokens.kind.get(token as usize);
    // The colon, the end of the line and the start of the block.
    let mut tokens = after..after.saturating_add(4);
    let first = tokens.find(|&token| {
        use TokenKind::{Indent, LineEnd, Operator};
        !matches!(kind(token), Some(Operator | LineEnd | Indent))
    });
    let Some(first) = first.filter(|&token| kind(token) == Some(&TokenKind::Text)) else {
        return Vec::new();
    };
    (line_at(file, first)..)
        .zip(inside(file, first).lines())
        .collect()
}

/// Writes down each field whose unit stands in a comment: beside it, above it, in Python below it,
/// or at its type. Gives the types, by their row in `Tree::items`, whose comment names a unit.
fn note_members(
    file: &FileText<'_>,
    remarks: &[Comment<'_>],
    notes: &mut Notes<'_>,
) -> Result<HashSet<u32>, Reason> {
    let lines = told_lines(remarks);
    // Several fields can stand on one line, and the lines above are looked at once.
    let mut last = (0, false);
    let mut is_told_at = |token: u32| {
        let line = line_at(file, token);
        if last.0 != line {
            let mut top = line;
            while !lines.contains(&top)
                && let Some(first) = mark_above(file, top)
            {
                top = first;
            }
            last = (line, lines.contains(&top));
        }
        last.1
    };
    let mut types = HashSet::new();
    let mut members = HashSet::new();
    for own in &file.tree.types {
        let Some(item) = file.tree.items.get(own.item as usize) else {
            continue;
        };
        let mut text = docstring(file, item.signature.last + 1).into_iter();
        if text.any(|(_, text)| names_a_unit(text)) || is_told_at(item.span.first) {
            types.insert(own.item);
            members.extend(own.members.numbers());
        }
    }
    for (row, member) in (0_u32..).zip(&file.tree.members) {
        if members.contains(&row) || is_told_at(member.name) || is_told_below(file, member.name) {
            notes.add(TOLD_MEMBER, 0, None, i64::from(row))?;
        }
    }
    Ok(types)
}

/// True when the statement behind that of `token` is a text of Python that names a unit.
fn is_told_below(file: &FileText<'_>, token: u32) -> bool {
    let kinds = file.tokens.kind.iter().skip(token as usize);
    let mut kinds = (token..).zip(kinds);
    file.language == SourceLanguage::Python
        && kinds.any(|(_, kind)| *kind == TokenKind::LineEnd)
        && kinds
            .next()
            .is_some_and(|(at, kind)| *kind == TokenKind::Text && names_a_unit(inside(file, at)))
}

/// The lines for which a comment names a unit: the line beside it, or the one below it.
fn told_lines(remarks: &[Comment<'_>]) -> HashSet<u32> {
    let mut lines = HashSet::new();
    for own in remarks {
        // The comments of several lines are one text.
        let goes_on = own.is_alone && lines.contains(&own.first);
        if names_a_unit(own.text) || goes_on {
            lines.insert(own.last() + u32::from(own.is_alone));
        }
    }
    lines
}

/// Writes down the parameters that a comment lists and the names that it writes as code.
fn note_doc(doc: &[(u32, &str)], row: i64, notes: &mut Notes<'_>) -> Result<(), Reason> {
    note_parameters(doc, row, notes)?;
    for &(line, text) in doc {
        for code in parts(text).skip(1).step_by(2) {
            let name = code.strip_suffix("()").unwrap_or(code);
            if is_name(name) {
                notes.add(CODE, line, Some(name), row)?;
            }
        }
    }
    Ok(())
}

fn note_parameters(doc: &[(u32, &str)], row: i64, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let mut section = Section::None;
    for (at, &(line, text)) in doc.iter().enumerate() {
        let next = doc.get(at + 1).map_or("", |(_, next)| next.trim());
        let listed = section.parameters(text, next).or_else(|| tagged(text));
        for name in listed.into_iter().flat_map(|names| names.split(',')) {
            let name = name.trim().trim_start_matches('*');
            notes.add(PARAMETER, line, Some(name), row)?;
        }
    }
    Ok(())
}

/// The part of a docstring that lists parameters.
enum Section {
    None,
    /// `Args:` at this depth, and the depth of its entries once there is one.
    Google(usize, Option<usize>),
    /// `Parameters` with a line below it, at this depth.
    Numpy(usize),
}

impl Section {
    /// The parameters that this line of a list starts to describe, with commas between them. `next`
    /// is the line behind it.
    fn parameters<'a>(&mut self, text: &'a str, next: &str) -> Option<&'a str> {
        let own = text.trim();
        let depth = text.len() - text.trim_start().len();
        if own.is_empty() {
            return None;
        }
        let is_ruled = next.len() > 2 && next.bytes().all(|byte| byte == b'-');
        if is_ruled {
            let is_list = matches!(own, "Parameters" | "Other Parameters");
            *self = if is_list {
                Self::Numpy(depth)
            } else {
                Self::None
            };
            return None;
        }
        if matches!(own, "Args:" | "Arguments:" | "Parameters:") {
            *self = Self::Google(depth, None);
            return None;
        }
        // `name: text`, `name (type): text` or `name, other : type`.
        let end = own.find([':', '(']).unwrap_or(own.len());
        let names = own[..end].trim_end();
        let is_entry = match self {
            Self::Google(head, _) if depth <= *head => {
                *self = Self::None;
                false
            }
            Self::Google(_, entries) => *entries.get_or_insert(depth) == depth && end < own.len(),
            Self::Numpy(head) => depth == *head && !own[end..].starts_with('('),
            Self::None => false,
        };
        let mut all = names.split(',');
        let is_list = all.all(|name| is_name(name.trim().trim_start_matches('*')));
        (is_entry && is_list).then_some(names)
    }
}

/// The name in `@param {type} [name=1] text` and in `:param type name: text`.
fn tagged(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let mut marks = [":param ", ":parameter ", ":arg ", ":argument "].iter();
    if let Some(listed) = marks.find_map(|mark| text.strip_prefix(mark)) {
        let (listed, _) = listed.split_once(':')?;
        let (name, more) = start(listed.split_whitespace().next_back()?)?;
        return more.is_empty().then_some(name);
    }
    let mut rest = text.strip_prefix("@param")?.trim_start();
    if rest.starts_with('{') {
        let mut depth = 0_u32;
        let end = rest.find(|sign: char| {
            depth = match sign {
                '{' => depth + 1,
                '}' => depth.saturating_sub(1),
                _ => depth,
            };
            depth == 0
        })?;
        rest = rest[end + 1..].trim_start();
    }
    start(rest.trim_start_matches('[')).map(|(name, _)| name)
}

/// The name at the start of a text, without the stars of Python, and what stands behind it.
fn start(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start_matches('*');
    let end = text.find(|sign: char| !(sign.is_alphanumeric() || sign == '_' || sign == '$'));
    let (name, rest) = text.split_at(end.unwrap_or(text.len()));
    is_name(name).then_some((name, rest))
}

fn is_name(word: &str) -> bool {
    let is_start = |sign: char| sign.is_alphabetic() || sign == '_' || sign == '$';
    word.starts_with(is_start) && word.chars().all(|sign| is_start(sign) || sign.is_numeric())
}
