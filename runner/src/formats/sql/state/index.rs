//! Index keys retain order and direction. An expression is not a column.

use super::{Reason, Schema, SqlStatement, Steps, Table, identifier, parts, relation};
use crate::engine::answer::Place;

#[derive(Debug)]
pub(super) struct Index {
    pub(super) original: super::overlap::Identity,
    pub(super) created: usize,
    pub(super) place: Place,
    pub(super) keys: Vec<Key>,
    pub(super) unique: bool,
    pub(super) scope: Scope,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Scope {
    pub(super) method: Method,
    pub(super) included: Vec<String>,
    pub(super) predicate: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Method {
    Btree,
    Hash,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Key {
    pub(super) name: String,
    pub(super) descending: bool,
    nulls_first: bool,
}

impl Schema {
    pub(super) fn create_index(
        &mut self,
        at: &mut Steps<'_, '_>,
        statement: &SqlStatement,
    ) -> Result<(), Reason> {
        let unique = at.eat(&["unique"]);
        if !at.eat(&["index"]) {
            return Err(Reason::UnknownForm);
        }
        at.eat(&["concurrently"]);
        let name = identifier(at)?;
        if !at.eat(&["on"]) {
            return Err(Reason::UnknownForm);
        }
        let target = relation(at)?;
        let full = target.sibling(name.clone());
        if self.occupied(&full) {
            return Err(Reason::UnknownForm);
        }
        let table = self.tables.get_mut(&target).ok_or(Reason::UnknownForm)?;
        let method = if at.eat(&["using", "hash"]) {
            Method::Hash
        } else {
            at.eat(&["using", "btree"]);
            Method::Btree
        };
        let keys = table.keys(at)?;
        let included = table.included(at)?;
        if method == Method::Hash && (unique || keys.len() != 1 || !included.is_empty()) {
            return Err(Reason::UnknownForm);
        }
        let predicate = if at.eat(&["where"]) {
            if at.rest().is_empty() {
                return Err(Reason::UnknownForm);
            }
            Some(super::super::text(at.rest()))
        } else if at.rest().is_empty() {
            None
        } else {
            return Err(Reason::UnknownForm);
        };
        let scope = Scope {
            method,
            included,
            predicate,
        };
        let original = super::overlap::Identity {
            table: target.clone(),
            keys: keys.clone(),
            scope: scope.clone(),
            name: name.clone(),
        };
        self.created += 1;
        table.indexes.insert(
            name,
            Index {
                original,
                created: self.created,
                place: Place::lines(&statement.path, statement.lines),
                keys,
                unique,
                scope,
            },
        );
        self.owners.insert(full, target);
        Ok(())
    }
}

impl Table {
    fn included(&self, at: &mut Steps<'_, '_>) -> Result<Vec<String>, Reason> {
        if !at.eat(&["include"]) {
            return Ok(Vec::new());
        }
        self.fields(at, |name, _| name)
    }

    fn fields<T>(
        &self,
        at: &mut Steps<'_, '_>,
        read: impl Fn(String, &mut Steps<'_, '_>) -> T,
    ) -> Result<Vec<T>, Reason> {
        let body = at
            .group()?
            .filter(|b| !b.is_empty())
            .ok_or(Reason::UnknownForm)?;
        let mut fields = Vec::new();
        for part in parts(body) {
            let mut field = Steps::new(part);
            let name = identifier(&mut field)?;
            if !self.columns.contains_key(&name) {
                return Err(Reason::UnknownForm);
            }
            fields.push(read(name, &mut field));
            super::alter::end(&field)?;
        }
        Ok(fields)
    }

    fn keys(&self, at: &mut Steps<'_, '_>) -> Result<Vec<Key>, Reason> {
        self.fields(at, |name, field| {
            let descending = field.eat(&["desc"]);
            if !descending {
                field.eat(&["asc"]);
            }
            let nulls_first = if field.eat(&["nulls", "first"]) {
                true
            } else if field.eat(&["nulls", "last"]) {
                false
            } else {
                descending
            };
            Key {
                name,
                descending,
                nulls_first,
            }
        })
    }
}
