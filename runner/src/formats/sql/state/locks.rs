//! PostgreSQL lock estimates for new statements on pre-existing tables.

use std::collections::BTreeMap;

use super::super::lexer;
use super::{Place, Reason, Relation, SqlStatement, Steps, Work, alter::end, identifier};
use crate::engine::answer::{Finding, Gap};

mod alter;
mod timeout;
use timeout::Timeout;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect {
    Metadata,
    Scan,
    Rewrite,
    Index,
    Concurrent,
}

impl Effect {
    fn message(self, timeout: &Timeout) -> Option<String> {
        let bounded = timeout.bounded();
        if self == Self::Concurrent || self == Self::Metadata && bounded {
            return None;
        }
        let mode = if self == Self::Index {
            "SHARE blocks writers and conflicts with 5 of 8 lock modes"
        } else {
            "ACCESS EXCLUSIVE blocks readers and writers and conflicts with 8 of 8 lock modes"
        };
        let cost = match self {
            Self::Metadata => "no rewrite",
            Self::Scan => "possible table scan, no rewrite",
            Self::Rewrite => "rewrite required",
            Self::Index => "index build scans the table",
            Self::Concurrent => return None,
        };
        let advice = if bounded {
            "The lock timeout only bounds the wait."
        } else {
            "No positive lock timeout is visible."
        };
        Some(format!("{mode} ({cost}). {advice}"))
    }
}

#[derive(Default)]
struct History {
    tables: BTreeMap<Relation, alter::Definition>,
    timeout: Timeout,
}

pub(crate) fn migration_locks(
    steps: &[&SqlStatement],
    before: usize,
    version: u16,
    work: &Work,
) -> Result<Vec<(Finding, bool)>, Gap> {
    if !(12..=18).contains(&version) {
        return Err(Gap::whole(Reason::UnknownForm));
    }
    let mut history = History::default();
    let mut hits = Vec::new();
    let mut previous = None;
    for (number, statement) in steps.iter().enumerate() {
        let place = Place::lines(&statement.path, statement.lines);
        work.draw(statement.text.len() as u64 + 1)
            .map_err(|why| place.gap(why))?;
        if previous != Some(&statement.path) {
            if history.timeout.transaction {
                return Err(place.gap(Reason::UnknownForm));
            }
            history.timeout = Timeout::default();
            previous = Some(&statement.path);
        }
        let change = history
            .step(&statement.text, number)
            .map_err(|why| place.gap(why))?;
        if let Some((created, effect)) = change
            && number >= before
            && created < before
            && let Some(message) = effect.message(&history.timeout)
        {
            hits.push((Finding::new(place, message), effect == Effect::Index));
        }
    }
    if history.timeout.transaction {
        return Err(Gap::whole(Reason::UnknownForm));
    }
    Ok(hits)
}

impl History {
    fn step(&mut self, sql: &str, number: usize) -> Result<Option<(usize, Effect)>, Reason> {
        let tokens = lexer::tokens(sql)?;
        let mut at = Steps::new(&tokens);
        if self.timeout.setting(&mut at)? {
            return Ok(None);
        }
        if at.eat(&["select"]) {
            read_query(&mut at)?;
            return Ok(None);
        }
        if at.eat(&["create", "schema"]) {
            at.eat(&["if", "not", "exists"]);
            identifier(&mut at)?;
            end(&at)?;
            return Ok(None);
        }
        if at.eat(&["create", "table"]) {
            let target = relation(&mut at)?;
            let definition = alter::Definition::read(&mut at, number)?;
            end(&at)?;
            if self.tables.insert(target, definition).is_some() {
                return Err(Reason::UnknownForm);
            }
            return Ok(None);
        }
        if at.eat(&["drop", "table"]) {
            let target = relation(&mut at)?;
            end(&at)?;
            let created = self
                .tables
                .remove(&target)
                .ok_or(Reason::UnknownForm)?
                .created;
            return Ok(Some((created, Effect::Metadata)));
        }
        if at.eat(&["alter", "table"]) {
            at.eat(&["only"]);
            let target = relation(&mut at)?;
            let mut table = self.tables.remove(&target).ok_or(Reason::UnknownForm)?;
            let created = table.created;
            let (to, effect) = if at.eat(&["rename", "to"]) {
                let to = target.sibling(identifier(&mut at)?);
                end(&at)?;
                (to, Effect::Metadata)
            } else {
                (target, table.effect(&mut at)?)
            };
            if self.tables.insert(to, table).is_some() {
                return Err(Reason::UnknownForm);
            }
            return Ok(Some((created, effect)));
        }
        if at.eat(&["create"]) {
            return self.index(&mut at).map(Some);
        }
        Err(Reason::UnknownForm)
    }

    fn index(&self, at: &mut Steps<'_, '_>) -> Result<(usize, Effect), Reason> {
        at.eat(&["unique"]);
        if !at.eat(&["index"]) {
            return Err(Reason::UnknownForm);
        }
        let concurrent = at.eat(&["concurrently"]);
        if concurrent && self.timeout.transaction {
            return Err(Reason::UnknownForm);
        }
        if (concurrent && at.eat(&["if", "not", "exists"])) || !at.is_at(0, "on") {
            identifier(at)?;
        }
        if !at.eat(&["on"]) {
            return Err(Reason::UnknownForm);
        }
        let target = relation(at)?;
        let created = self.tables.get(&target).ok_or(Reason::UnknownForm)?.created;
        if at.eat(&["using"]) {
            identifier(at)?;
        }
        let _keys = at
            .group()?
            .filter(|keys| !keys.is_empty())
            .ok_or(Reason::UnknownForm)?;
        if at.eat(&["include"]) {
            at.group()?.ok_or(Reason::UnknownForm)?;
        }
        if at.eat(&["where"]) {
            if at.rest().is_empty() {
                return Err(Reason::UnknownForm);
            }
        } else {
            end(at)?;
        }
        Ok((
            created,
            if concurrent {
                Effect::Concurrent
            } else {
                Effect::Index
            },
        ))
    }
}

// Assume the standard public schema. A change to search_path stays open.
fn relation(at: &mut Steps<'_, '_>) -> Result<Relation, Reason> {
    let mut target = super::relation(at)?;
    if target.schema.as_deref() == Some("public") {
        target.schema = None;
    }
    Ok(target)
}

// Read only simple projections. A function could execute dynamic SQL.
fn read_query(at: &mut Steps<'_, '_>) -> Result<(), Reason> {
    if at.eat(&["count"]) {
        let mut arg = Steps::new(at.group()?.ok_or(Reason::UnknownForm)?);
        if !arg.eat_sign("*") {
            return Err(Reason::UnknownForm);
        }
        end(&arg)?;
    } else if at.peek().is_some_and(|t| t.form == lexer::Form::Value) {
        at.bump();
    } else if !at.eat_sign("*") {
        identifier(at)?;
    }
    if at.eat(&["as"]) {
        identifier(at)?;
    }
    if at.eat(&["from"]) {
        relation(at)?;
    }
    end(at)
}
