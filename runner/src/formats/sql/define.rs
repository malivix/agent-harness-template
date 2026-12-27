//! Statements that make, change or remove something.

use super::super::SqlKind;
use super::clause;
use super::lexer::Token;
use super::names::{Names, Steps, parts};
use crate::engine::answer::Reason;

/// What `CREATE` can make beside tables, indexes and views.
const OTHERS: &[&str] = &[
    "access",
    "aggregate",
    "cast",
    "collation",
    "constraint",
    "conversion",
    "database",
    "domain",
    "event",
    "extension",
    "function",
    "group",
    "language",
    "operator",
    "policy",
    "procedure",
    "publication",
    "role",
    "rule",
    "schema",
    "sequence",
    "server",
    "statistics",
    "subscription",
    "tablespace",
    "text",
    "transform",
    "trigger",
    "trusted",
    "type",
    "user",
];

pub(super) fn create(tokens: &[Token<'_>], names: &mut Names) -> Result<SqlKind, Reason> {
    let mut steps = Steps::new(tokens);
    steps.bump();
    steps.eat(&["or", "replace"]);
    while steps.eat_any(&[
        "global",
        "local",
        "materialized",
        "recursive",
        "temp",
        "temporary",
        "unique",
        "unlogged",
    ]) {}
    if steps.eat(&["table"]) || steps.eat(&["foreign", "table"]) {
        steps.eat(&["if", "not", "exists"]);
        names.tables.add(steps.path()?);
        // In the dialect with backquotes `KEY` begins an index. Here it is a name.
        let has_keys = tokens.iter().any(|token| token.text.starts_with('`'));
        let is_key = |pair: &[Token<'_>]| {
            matches!(pair[0].text, "(" | ",") && (pair[1].is("key") || pair[1].is("index"))
        };
        if has_keys && tokens.windows(2).any(is_key) {
            return Err(Reason::UnknownForm);
        }
        table(steps, names)?;
    } else if steps.eat(&["index"]) {
        index(steps, names)?;
    } else if steps.eat(&["view"]) {
        steps.eat(&["if", "not", "exists"]);
        names.tables.add(steps.path()?);
        if let Some(columns) = steps.group()? {
            clause::expression(columns, names)?;
        }
        query(steps, names)?;
    } else {
        // `CREATE SCHEMA` can hold other statements.
        let is_known = OTHERS.iter().any(|word| steps.is_at(0, word));
        let holds_more = steps.is_at(0, "schema") && tokens[1..].iter().any(|t| t.is("create"));
        if !is_known || holds_more {
            return Err(Reason::UnknownForm);
        }
        return Ok(SqlKind::Other);
    }
    Ok(SqlKind::Create)
}

/// What stands behind the name of a table.
fn table(mut steps: Steps<'_, '_>, names: &mut Names) -> Result<(), Reason> {
    if steps.eat(&["partition", "of"]) {
        names.tables.add(steps.path()?);
    } else if steps.eat(&["of"]) {
        steps.path()?;
    }
    if let Some(group) = steps.group()? {
        for part in parts(group).filter(|_| !group.is_empty()) {
            element(part, names)?;
        }
    }
    while let Some(token) = steps.peek() {
        if token.is("as") {
            return query(steps, names);
        }
        if steps.eat(&["inherits"]) {
            let parents = steps.group()?.unwrap_or_default();
            for parent in parts(parents).filter(|parent| !parent.is_empty()) {
                names.tables.add(Steps::new(parent).path()?);
            }
        } else if steps.eat(&["partition", "by"]) {
            steps.name()?;
            clause::expression(steps.group()?.unwrap_or_default(), names)?;
        } else if steps.group()?.is_none() {
            steps.bump();
        }
    }
    Ok(())
}

/// A query behind `AS`.
fn query(mut steps: Steps<'_, '_>, names: &mut Names) -> Result<(), Reason> {
    while !steps.eat(&["as"]) {
        if steps.group()?.is_none() {
            steps.peek().ok_or(Reason::UnknownForm)?;
            steps.bump();
        }
    }
    if steps.is_at(0, "execute") {
        return Err(Reason::UnknownForm);
    }
    clause::read(steps.rest(), names)
}

fn index(mut steps: Steps<'_, '_>, names: &mut Names) -> Result<(), Reason> {
    steps.eat(&["concurrently"]);
    steps.eat(&["if", "not", "exists"]);
    if !steps.is_at(0, "on") {
        steps.path()?;
    }
    if !steps.eat(&["on"]) {
        return Err(Reason::UnknownForm);
    }
    steps.eat(&["only"]);
    names.tables.add(steps.path()?);
    rules(steps, names)
}

/// A column or a rule in the brackets of `CREATE TABLE`, or behind `ADD`.
fn element(tokens: &[Token<'_>], names: &mut Names) -> Result<(), Reason> {
    let mut steps = Steps::new(tokens);
    if steps.eat(&["like"]) {
        names.tables.add(steps.path()?);
        return Ok(());
    }
    if steps.eat(&["constraint"]) {
        steps.name()?;
        return rules(steps, names);
    }
    let is_rule = ["check", "foreign", "primary", "unique"]
        .iter()
        .any(|word| steps.is_at(0, word))
        || (steps.is_at(0, "exclude") && (steps.is_at(1, "using") || steps.is_sign(1, "(")));
    if !is_rule {
        names.columns.add(steps.name()?);
    }
    rules(steps, names)
}

/// Finds the columns and tables in rules such as `CHECK (...)` and `REFERENCES ...`. Brackets with
/// options hold no columns, and those of a type hold no names.
fn rules(mut steps: Steps<'_, '_>, names: &mut Names) -> Result<(), Reason> {
    let mut has_options = false;
    while let Some(token) = steps.peek() {
        if let Some(group) = steps.group()? {
            if !has_options {
                clause::expression(group, names)?;
            }
            continue;
        }
        steps.bump();
        has_options = ["identity", "options", "set", "with"]
            .iter()
            .any(|word| token.is(word));
        if token.is("references") {
            names.tables.add(steps.path()?);
        } else if token.is("where") && !steps.is_sign(0, "(") {
            return clause::expression(steps.rest(), names);
        }
    }
    Ok(())
}

pub(super) fn alter(tokens: &[Token<'_>], names: &mut Names) -> Result<SqlKind, Reason> {
    let mut steps = Steps::new(tokens);
    steps.bump();
    if !steps.eat(&["table"]) && !steps.eat(&["foreign", "table"]) {
        return Ok(SqlKind::Other);
    }
    if steps.is_at(0, "all") {
        return Err(Reason::UnknownForm);
    }
    steps.eat(&["if", "exists"]);
    steps.eat(&["only"]);
    names.tables.add(steps.path()?);
    steps.eat_sign("*");
    for part in parts(steps.rest()) {
        action(Steps::new(part), names)?;
    }
    Ok(SqlKind::Alter)
}

fn action(mut steps: Steps<'_, '_>, names: &mut Names) -> Result<(), Reason> {
    if steps.eat(&["add"]) {
        let is_column = steps.eat(&["column"]);
        if is_column || steps.is_at(0, "if") {
            steps.eat(&["if", "not", "exists"]);
        }
        return element(steps.rest(), names);
    }
    let is_drop = steps.eat(&["drop"]);
    if is_drop || steps.eat(&["alter"]) {
        if steps.eat(&["constraint"]) {
            return Ok(());
        }
        steps.eat(&["column"]);
        steps.eat(&["if", "exists"]);
        names.columns.add(steps.name()?);
        while !is_drop && steps.peek().is_some() {
            if steps.eat(&["using"]) {
                return clause::expression(steps.rest(), names);
            }
            steps.bump();
        }
        return Ok(());
    }
    if steps.eat(&["rename"]) {
        if steps.eat(&["to"]) {
            names.tables.add(steps.path()?);
        } else if !steps.eat(&["constraint"]) {
            steps.eat(&["column"]);
            names.columns.add(steps.name()?);
            if !steps.eat(&["to"]) {
                return Err(Reason::UnknownForm);
            }
            names.columns.add(steps.name()?);
        }
        return Ok(());
    }
    let has_table = steps.eat(&["attach", "partition"])
        || steps.eat(&["detach", "partition"])
        || steps.eat(&["no", "inherit"])
        || steps.eat(&["inherit"]);
    if has_table {
        names.tables.add(steps.path()?);
        return Ok(());
    }
    let is_known = steps.eat_any(&[
        "cluster", "disable", "enable", "force", "no", "not", "of", "options", "owner", "replica",
        "reset", "set", "validate",
    ]);
    is_known.then_some(()).ok_or(Reason::UnknownForm)
}

pub(super) fn drop(tokens: &[Token<'_>], names: &mut Names) -> Result<SqlKind, Reason> {
    let mut steps = Steps::new(tokens);
    steps.bump();
    let has_tables = steps.eat(&["table"])
        || steps.eat(&["view"])
        || steps.eat(&["materialized", "view"])
        || steps.eat(&["foreign", "table"]);
    if has_tables {
        steps.eat(&["if", "exists"]);
        table_list(steps.rest(), names)?;
    }
    Ok(SqlKind::Drop)
}

/// Tables with commas between them, up to the first other word.
fn table_list(tokens: &[Token<'_>], names: &mut Names) -> Result<(), Reason> {
    let mut steps = Steps::new(tokens);
    loop {
        steps.eat(&["only"]);
        names.tables.add(steps.path()?);
        steps.eat_sign("*");
        if !steps.eat_sign(",") {
            return Ok(());
        }
    }
}
