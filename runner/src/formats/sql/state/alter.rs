//! Replay only complete changes. A failed parse must not alter a table.

use super::SqlStatement;
use super::{Column, Constraint, Reason, Relation, Schema, Steps, Table, identifier, relation};
use crate::engine::Work;

impl Relation {
    pub(super) fn sibling(&self, name: String) -> Self {
        Self {
            schema: self.schema.clone(),
            name,
        }
    }
}

pub(super) fn end(at: &Steps<'_, '_>) -> Result<(), Reason> {
    at.rest()
        .is_empty()
        .then_some(())
        .ok_or(Reason::UnknownForm)
}

impl Schema {
    pub(super) fn occupied(&self, name: &Relation) -> bool {
        self.tables.contains_key(name) || self.owners.contains_key(name)
    }

    pub(super) fn change(
        &mut self,
        at: &mut Steps<'_, '_>,
        work: &Work,
        statement: &SqlStatement,
    ) -> Result<(), Reason> {
        if at.eat(&["alter", "table"]) {
            let from = relation(at)?;
            if at.eat(&["rename", "to"]) {
                let to = from.sibling(identifier(at)?);
                end(at)?;
                return self.rename(&from, to, work);
            }
            let added = self
                .tables
                .get_mut(&from)
                .ok_or(Reason::UnknownForm)?
                .change(
                    at,
                    work,
                    &mut Definition {
                        target: &from,
                        statement,
                        generations: self.generations.entry(from.clone()).or_default(),
                    },
                )?;
            if let Some(name) = added {
                let column = &self.tables[&from].columns[&name];
                if let Some(parent) = self.parent(column)? {
                    self.references.insert(column.original.clone(), parent);
                }
            }
            return Ok(());
        }
        if at.eat(&["drop", "index"]) {
            let index = relation(at)?;
            end(at)?;
            let target = self.owners.get(&index).ok_or(Reason::UnknownForm)?;
            self.tables
                .get_mut(target)
                .ok_or(Reason::UnknownForm)?
                .indexes
                .remove(&index.name);
            self.owners.remove(&index);
            return Ok(());
        }
        if at.eat(&["drop", "table"]) {
            let name = relation(at)?;
            end(at)?;
            let table = self.tables.remove(&name).ok_or(Reason::UnknownForm)?;
            work.draw((table.indexes.len() + table.columns.len()) as u64)?;
            for index in table.indexes.into_keys() {
                self.owners.remove(&name.sibling(index));
            }
            return Ok(());
        }
        Err(Reason::UnknownForm)
    }

    fn rename(&mut self, from: &Relation, to: Relation, work: &Work) -> Result<(), Reason> {
        if self.occupied(&to) {
            return Err(Reason::UnknownForm);
        }
        work.draw(
            self.tables
                .get(from)
                .ok_or(Reason::UnknownForm)?
                .indexes
                .len() as u64,
        )?;
        let table = self.tables.remove(from).ok_or(Reason::UnknownForm)?;
        for index in table.indexes.keys() {
            self.owners.insert(to.sibling(index.clone()), to.clone());
        }
        self.tables.insert(to, table);
        Ok(())
    }
}

struct Definition<'a> {
    target: &'a Relation,
    statement: &'a SqlStatement,
    generations: &'a mut std::collections::BTreeMap<String, usize>,
}

impl Table {
    fn change(
        &mut self,
        at: &mut Steps<'_, '_>,
        work: &Work,
        definition: &mut Definition<'_>,
    ) -> Result<Option<String>, Reason> {
        if at.eat(&["add", "column"]) {
            let name = identifier(at)?;
            if self.columns.contains_key(&name) {
                return Err(Reason::UnknownForm);
            }
            let mut column = Column::read(at, definition.target, &name, definition.statement)?;
            if column.key == Constraint::Primary {
                work.draw(self.columns.len() as u64)?;
            }
            if column.key == Constraint::Primary
                && self.columns.values().any(|c| c.key == Constraint::Primary)
            {
                return Err(Reason::UnknownForm);
            }
            column.original.record(definition.generations);
            self.columns.insert(name.clone(), column);
            return Ok(Some(name));
        }
        let rename = at.eat(&["rename", "column"]);
        if !rename && !at.eat(&["drop", "column"]) {
            return Err(Reason::UnknownForm);
        }
        let from = identifier(at)?;
        // Only this table's indexed columns can change. Reserve key visits
        // and predicate scans before changing any of them.
        for index in self.indexes.values() {
            let inputs = index.keys.len() + index.scope.included.len();
            let bytes = index.scope.predicate.as_ref().map_or(0, String::len);
            work.draw((1 + inputs + bytes) as u64)?;
        }
        self.unreferenced_in_predicates(&from)?;
        if rename && at.eat(&["to"]) {
            let to = identifier(at)?;
            end(at)?;
            if self.columns.contains_key(&to) {
                return Err(Reason::UnknownForm);
            }
            let column = self.columns.remove(&from).ok_or(Reason::UnknownForm)?;
            self.columns.insert(to.clone(), column);
            for field in self
                .indexes
                .values_mut()
                .flat_map(|idx| &mut idx.scope.included)
            {
                if *field == from {
                    field.clone_from(&to);
                }
            }
            for key in self.indexes.values_mut().flat_map(|idx| &mut idx.keys) {
                if key.name == from {
                    key.name.clone_from(&to);
                }
            }
            return Ok(None);
        }
        end(at)?;
        if rename
            || self.indexes.values().any(|idx| {
                idx.scope.included.contains(&from) || idx.keys.iter().any(|k| k.name == from)
            })
        {
            return Err(Reason::UnknownForm);
        }
        self.columns.remove(&from).ok_or(Reason::UnknownForm)?;
        Ok(None)
    }

    fn unreferenced_in_predicates(&self, name: &str) -> Result<(), Reason> {
        for predicate in self
            .indexes
            .values()
            .filter_map(|i| i.scope.predicate.as_deref())
        {
            let tokens = super::super::lexer::tokens(predicate)?;
            let mut at = Steps::new(&tokens);
            while let Some(t) = at.peek() {
                if !t.is_name() {
                    at.bump();
                } else if identifier(&mut at)? == name {
                    return Err(Reason::UnknownForm);
                }
            }
        }
        Ok(())
    }
}
