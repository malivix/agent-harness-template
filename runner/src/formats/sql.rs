//! Reads SQL in the dialect of `PostgreSQL`, with names in backquotes and places such as `?` too.
//!
//! - Tables are those that a statement reads, changes, makes, renames or removes. A name that
//!   `WITH` made is none. A schema stays before its table.
//! - Columns are the names at a place where a column can stand, without their table. A name that
//!   the statement gave to a result is one too when it is read again, because only the schema can
//!   tell them apart.
//! - A statement of the kind `Other` has no tables and columns here. No row asks for them, and its
//!   text is there.
//! - A statement that hides other ones, such as `DO`, or that is not understood is a gap at its
//!   lines. So is a command for the program `psql`. Rows of data after `COPY` are left out.

mod clause;
mod define;
mod lexer;
pub(crate) use state::migration_locks;
mod names;
mod patterns;
pub(crate) use patterns::query_patterns;
mod state;
pub(crate) use state::{SqlFinding, overlaps, schema_columns, unindexed};

use std::sync::Arc;

use super::{FormatFile, Formats, SqlKind, SqlStatement};
use crate::engine::Work;
use crate::engine::answer::{Gap, LineRange, Reason};

use lexer::{Form, Token};
use names::Names;

/// Adds the rows of `file` to `Formats::statements`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
pub(super) fn read(file: &FormatFile<'_>, _work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let tokens = lexer::tokens(file.text)?;
    let (mut statements, mut gaps) = (Vec::new(), Vec::new());
    let mut rest = &tokens[..];
    while !rest.is_empty() {
        let (count, is_whole) = length(rest);
        let (statement, after) = rest.split_at(count);
        rest = after.get(1..).unwrap_or_default();
        let (Some(first), Some(last)) = (statement.first(), statement.last()) else {
            continue;
        };
        if first.is("delimiter") {
            // From here on another sign ends the statements.
            return Err(Reason::UnknownForm);
        }
        let lines = LineRange {
            first: first.line,
            last: last.last_line,
        };
        let read = is_whole.then_some(()).ok_or(Reason::UnknownForm);
        match read.and_then(|()| read_one(statement)) {
            Ok((kind, names)) => statements.push(SqlStatement {
                path: Arc::clone(file.path),
                lines,
                kind,
                tables: names.tables.into_list(),
                columns: names.columns.into_list(),
                text: text(statement),
            }),
            Err(reason) => gaps.push(Gap {
                path: Arc::clone(file.path),
                lines: Some(lines),
                reason,
            }),
        }
    }
    into.statements.append(&mut statements);
    into.gaps.append(&mut gaps);
    Ok(())
}

/// The number of tokens before the `;` that ends the first statement, and false when it has a
/// body with statements that does not end.
fn length(tokens: &[Token<'_>]) -> (usize, bool) {
    let has_body = has_body(tokens);
    let mut depth = 0_i32;
    // Inside of a body, the open `BEGIN` and `CASE`.
    let mut body = 0_u32;
    for (index, token) in tokens.iter().enumerate() {
        match token.text {
            "(" => depth += 1,
            ")" => depth -= 1,
            ";" if depth <= 0 && body == 0 => return (index, true),
            _ if token.is("begin") && has_body && depth <= 0 => body += 1,
            _ if token.is("case") && body > 0 => body += 1,
            _ if token.is("end") => body = body.saturating_sub(1),
            _ => {}
        }
    }
    (tokens.len(), body == 0)
}

/// True for what can hold other statements. Elsewhere `begin` is a name.
fn has_body(tokens: &[Token<'_>]) -> bool {
    const KINDS: [&str; 4] = ["event", "function", "procedure", "trigger"];
    let mut words = tokens
        .iter()
        .take_while(|token| !matches!(token.text, "(" | ";"));
    let is_create = words.next().is_some_and(|token| token.is("create"));
    is_create
        && words
            .take(8)
            .any(|token| KINDS.iter().any(|kind| token.is(kind)))
}

fn read_one(tokens: &[Token<'_>]) -> Result<(SqlKind, Names), Reason> {
    let mut names = Names::default();
    let is_strange =
        |token: &Token<'_>| token.form == Form::Command || matches!(token.text, "{" | "}");
    if tokens.iter().any(is_strange) {
        return Err(Reason::UnknownForm);
    }
    let word = |index: usize| tokens.get(index).map_or("", Token::word);
    let first = word(0).to_ascii_lowercase();
    let kind = match first.as_str() {
        "create" => define::create(tokens, &mut names)?,
        "alter" => define::alter(tokens, &mut names)?,
        "drop" => define::drop(tokens, &mut names)?,
        "abort" | "analyze" | "begin" | "checkpoint" | "close" | "cluster" | "comment"
        | "commit" | "copy" | "deallocate" | "discard" | "end" | "fetch" | "grant" | "listen"
        | "load" | "lock" | "move" | "notify" | "pragma" | "reassign" | "refresh" | "reindex"
        | "release" | "reset" | "revoke" | "rollback" | "savepoint" | "security" | "set"
        | "show" | "start" | "truncate" | "unlisten" | "use" | "vacuum" => SqlKind::Other,
        "delete" | "insert" | "select" | "table" | "update" | "values" | "with" | "" => {
            clause::read(tokens, &mut names)?;
            kind(tokens).ok_or(Reason::UnknownForm)?
        }
        _ => return Err(Reason::UnknownForm),
    };
    Ok((kind, names))
}

/// The kind of a statement that reads or changes rows. It is the first word for that outside of
/// brackets, because the parts of `WITH` stand in brackets.
fn kind(tokens: &[Token<'_>]) -> Option<SqlKind> {
    let mut depth = 0_i32;
    for token in tokens {
        match token.text {
            "(" => depth += 1,
            ")" => depth -= 1,
            _ if depth > 0 => {}
            _ if token.is("select") || token.is("values") || token.is("table") => {
                return Some(SqlKind::Select);
            }
            _ if token.is("insert") => return Some(SqlKind::Insert),
            _ if token.is("update") => return Some(SqlKind::Update),
            _ if token.is("delete") => return Some(SqlKind::Delete),
            _ => {}
        }
    }
    // `(SELECT ...)` alone.
    let is_in_brackets = tokens.first().is_some_and(|token| token.text == "(");
    is_in_brackets.then_some(SqlKind::Select)
}

fn text(tokens: &[Token<'_>]) -> String {
    let mut text = String::new();
    let mut end = tokens.first().map_or(0, |token| token.start);
    for token in tokens {
        if token.start > end {
            text.push(' ');
        }
        text.push_str(token.text);
        end = token.start + token.text.len();
    }
    text
}

/// A rule must contain a single readable query against a named relation.
/// Only inspect the tokens. A project query is never executed.
pub(crate) fn declared_query(text: &str) -> bool {
    let Ok(mut tokens) = lexer::tokens(text) else {
        return false;
    };
    if tokens.last().is_some_and(|t| t.text == ";") {
        tokens.pop();
    }
    if !tokens.first().is_some_and(|t| t.is("select")) || tokens.iter().any(|t| t.text == ";") {
        return false;
    }
    let unfinished = |t: &Token<'_>| {
        (t.form == Form::Sign && t.text != ")")
            || clause::is_reserved(t.word())
            || ["where", "having", "join", "as", "from", "order", "group"]
                .iter()
                .any(|word| t.is(word))
    };
    if tokens.last().is_none_or(unfinished)
        || tokens
            .windows(2)
            .any(|w| w[1].text == ")" && unfinished(&w[0]) && !matches!(w[0].text, "*" | "("))
    {
        return false;
    }
    match read_one(&tokens) {
        Ok((SqlKind::Select, names)) => !names.tables.into_list().is_empty(),
        _ => false,
    }
}

/// One list per SQL membership expression. Never join separate predicates.
/// A subquery gets its values elsewhere. A parameter in a literal list
/// makes that list uncertain.
pub(crate) fn membership(text: &str) -> Result<Vec<Vec<String>>, Reason> {
    let tokens = lexer::tokens(text)?;
    let mut groups = Vec::new();
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        at += 1;
        if !token.is("in") || tokens.get(at).is_none_or(|next| next.text != "(") {
            continue;
        }
        at += 1;
        if tokens
            .get(at)
            .is_some_and(|next| next.is("select") || next.is("with"))
        {
            continue;
        }
        let mut group = Vec::new();
        loop {
            let item = tokens.get(at).ok_or(Reason::UnknownForm)?;
            let raw = item.text;
            if let Some(quoted) = raw.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
                group.push(quoted.replace("''", "'"));
            } else if raw.bytes().all(|b| b.is_ascii_digit()) {
                group.push(raw.to_owned());
            } else {
                return Err(Reason::UnknownForm);
            }
            at += 1;
            let separator = tokens.get(at).ok_or(Reason::UnknownForm)?;
            at += 1;
            match separator.text {
                ")" => break,
                "," => {}
                _ => return Err(Reason::UnknownForm),
            }
        }
        groups.push(group);
    }
    Ok(groups)
}

#[cfg(test)]
mod tests;
