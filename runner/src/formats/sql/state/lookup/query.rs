//! Literal single-table filters and qualified inner joins.

use std::collections::BTreeMap;

use super::super::{Reason, Relation, Steps, identifier, relation};
use crate::formats::sql::lexer::{self, Form};

pub(super) struct Target {
    pub(super) table: Relation,
    pub(super) filters: Vec<(String, bool)>,
}

pub(super) fn read(sql: &str) -> Result<Vec<Target>, Reason> {
    let tokens = lexer::tokens(sql)?;
    let mut at = Steps::new(&tokens);
    if !at.eat(&["select"]) {
        return Err(Reason::UnknownForm);
    }
    while !at.eat(&["from"]) {
        let Some(token) = at.peek() else {
            return Ok(Vec::new());
        };
        if token.is("select") {
            return Err(Reason::UnknownForm);
        }
        at.bump();
    }
    let mut targets = BTreeMap::new();
    add(&mut at, &mut targets)?;
    while at.eat(&["join"]) || at.eat(&["inner", "join"]) {
        add(&mut at, &mut targets)?;
        if !at.eat(&["on"]) {
            return Err(Reason::UnknownForm);
        }
        predicates(&mut at, &mut targets)?;
    }
    if at.eat(&["where"]) {
        predicates(&mut at, &mut targets)?;
    }
    if !at.rest().is_empty() {
        return Err(Reason::UnknownForm);
    }
    Ok(targets.into_values().collect())
}

fn add(at: &mut Steps<'_, '_>, targets: &mut BTreeMap<String, Target>) -> Result<(), Reason> {
    let table = relation(at)?;
    let alias = if at.eat(&["as"])
        || at.peek().is_some_and(|t| {
            t.is_name() && !["where", "join", "inner", "on"].iter().any(|w| t.is(w))
        }) {
        identifier(at)?
    } else {
        table.name.clone()
    };
    let target = Target {
        table,
        filters: Vec::new(),
    };
    if targets.insert(alias, target).is_some() {
        return Err(Reason::UnknownForm);
    }
    Ok(())
}

fn predicates(
    at: &mut Steps<'_, '_>,
    targets: &mut BTreeMap<String, Target>,
) -> Result<(), Reason> {
    loop {
        let (table, name) = column(at, targets)?;
        let equality = at.eat_sign("=");
        if !equality {
            if !at.eat_sign(">") && !at.eat_sign("<") {
                return Err(Reason::UnknownForm);
            }
            at.eat_sign("=");
        }
        let target = targets.get_mut(&table).ok_or(Reason::UnknownForm)?;
        target.filters.push((name, equality));
        if at
            .peek()
            .is_some_and(|t| t.form == Form::Value || t.text == "?")
        {
            at.bump();
        } else {
            let (other, field) = column(at, targets)?;
            if other == table {
                return Err(Reason::UnknownForm);
            }
            let joined = targets.get_mut(&other).ok_or(Reason::UnknownForm)?;
            joined.filters.push((field, equality));
        }
        if !at.eat(&["and"]) {
            return Ok(());
        }
    }
}

fn column(
    at: &mut Steps<'_, '_>,
    targets: &BTreeMap<String, Target>,
) -> Result<(String, String), Reason> {
    let first = identifier(at)?;
    if at.eat_sign(".") {
        return Ok((first, identifier(at)?));
    }
    if targets.len() != 1 {
        return Err(Reason::UnknownForm);
    }
    Ok((
        targets.keys().next().ok_or(Reason::UnknownForm)?.clone(),
        first,
    ))
}
