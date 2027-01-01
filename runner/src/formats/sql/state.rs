//! Ordered schema changes for requested database checks.

use std::collections::BTreeMap;

use super::SqlStatement;
use super::lexer::Form;
use super::names::{Steps, parts};
use crate::engine::Work;
use crate::engine::answer::{Place, Reason};

mod alter;
mod columns;
use columns::FieldId;
pub(crate) use columns::schema_columns;
mod index;
mod locks;
pub(crate) use locks::migration_locks;
mod lookup;
pub(crate) use lookup::unindexed;
mod overlap;
use index::Index;
pub(crate) use overlap::{SqlFinding, overlaps};

/// Keep qualification separate. A quoted relation can itself contain a dot.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Relation {
    schema: Option<String>,
    name: String,
}

fn relation(at: &mut Steps<'_, '_>) -> Result<Relation, Reason> {
    let first = identifier(at)?;
    if !at.eat_sign(".") {
        return Ok(Relation {
            schema: None,
            name: first,
        });
    }
    let name = identifier(at)?;
    if at.is_sign(0, ".") {
        return Err(Reason::UnknownForm);
    }
    Ok(Relation {
        schema: Some(first),
        name,
    })
}

/// Existing search facts fold even quoted names. A migration must preserve
/// their case and leave truncation or locale-specific folding unresolved.
fn identifier(at: &mut Steps<'_, '_>) -> Result<String, Reason> {
    let token = at.peek().ok_or(Reason::UnknownForm)?;
    let name = match token.form {
        Form::Word if token.text.is_ascii() => token.text.to_ascii_lowercase(),
        Form::Quoted => token
            .text
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .ok_or(Reason::UnknownForm)?
            .replace("\"\"", "\""),
        Form::Word | Form::Value | Form::Sign | Form::Command => return Err(Reason::UnknownForm),
    };
    if name.is_empty() || name.len() > 63 || name.contains('\0') {
        return Err(Reason::UnknownForm);
    }
    at.bump();
    Ok(name)
}

#[cfg(test)]
mod tests;

#[derive(Debug, Default)]
struct Schema {
    tables: BTreeMap<Relation, Table>,
    owners: BTreeMap<Relation, Relation>,
    created: usize,
    generations: BTreeMap<Relation, BTreeMap<String, usize>>,
    references: BTreeMap<FieldId, FieldId>,
}

#[derive(Debug, Default)]
struct Table {
    columns: BTreeMap<String, Column>,
    indexes: BTreeMap<String, Index>,
}

#[derive(Debug)]
struct Column {
    source: Place,
    original: FieldId,
    reference: Option<(Relation, String)>,
    kind: String,
    key: Constraint,
    required: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Constraint {
    #[default]
    None,
    Unique,
    Primary,
}

impl Schema {
    #[cfg(test)]
    fn table(&self, schema: Option<&str>, name: &str) -> Option<&Table> {
        self.tables.get(&Relation {
            schema: schema.map(str::to_owned),
            name: name.to_owned(),
        })
    }

    fn apply(&mut self, statement: &SqlStatement, work: &Work) -> Result<(), Reason> {
        work.draw(statement.text.len() as u64 + 1)?;
        let tokens = super::lexer::tokens(&statement.text)?;
        let mut at = Steps::new(&tokens);
        if at.eat(&["create", "table"]) {
            let name = relation(&mut at)?;
            let mut table = Table::read(&mut at, &name, statement)?;
            if self.occupied(&name) || !at.rest().is_empty() {
                return Err(Reason::UnknownForm);
            }
            let generations = self.generations.entry(name.clone()).or_default();
            for column in table.columns.values_mut() {
                column.original.record(generations);
            }
            self.tables.insert(name.clone(), table);
            for field in self.tables[&name].columns.values() {
                if let Some(parent) = self.parent(field)? {
                    self.references.insert(field.original.clone(), parent);
                }
            }
            return Ok(());
        }
        if at.eat(&["create", "schema"]) {
            at.eat(&["if", "not", "exists"]);
            identifier(&mut at)?;
            return alter::end(&at);
        }
        if at.eat(&["create"]) {
            return self.create_index(&mut at, statement);
        }
        self.change(&mut at, work, statement)
    }

    // Resolve the referenced field at creation. Its spelling can change.
    fn parent(&self, field: &Column) -> Result<Option<FieldId>, Reason> {
        let Some((table, key)) = &field.reference else {
            return Ok(None);
        };
        let target = self
            .tables
            .get(table)
            .and_then(|t| t.columns.get(key))
            .ok_or(Reason::UnknownForm)?;
        Ok(Some(target.original.clone()))
    }
}

impl Table {
    fn read(
        at: &mut Steps<'_, '_>,
        relation: &Relation,
        statement: &SqlStatement,
    ) -> Result<Self, Reason> {
        let body = at
            .group()?
            .filter(|b| !b.is_empty())
            .ok_or(Reason::UnknownForm)?;
        let mut table = Self::default();
        for part in parts(body) {
            let mut field = Steps::new(part);
            let name = identifier(&mut field)?;
            let column = Column::read(&mut field, relation, &name, statement)?;
            if table.columns.insert(name, column).is_some() {
                return Err(Reason::UnknownForm);
            }
        }
        if table
            .columns
            .values()
            .filter(|col| col.key == Constraint::Primary)
            .count()
            > 1
        {
            return Err(Reason::UnknownForm);
        }
        Ok(table)
    }
}

impl Column {
    fn read(
        at: &mut Steps<'_, '_>,
        target: &Relation,
        name: &str,
        statement: &SqlStatement,
    ) -> Result<Self, Reason> {
        let mut column = Self {
            source: Place::lines(&statement.path, statement.lines),
            original: FieldId(target.clone(), name.to_owned(), 0),
            reference: None,
            kind: at
                .peek()
                .ok_or(Reason::UnknownForm)?
                .word()
                .to_ascii_uppercase(),
            key: Constraint::None,
            required: false,
        };
        if column.kind.is_empty() {
            return Err(Reason::UnknownForm);
        }
        at.bump();
        if let Some(size) = at.group()? {
            let [value] = size else {
                return Err(Reason::UnknownForm);
            };
            let length = value.text.parse::<u32>().ok().filter(|&n| n > 0);
            let n = length.ok_or(Reason::UnknownForm)?;
            column.kind = format!("{}({n})", column.kind);
        }
        while !at.rest().is_empty() {
            if at.eat(&["primary", "key"]) {
                column.key = Constraint::Primary;
            } else if at.eat(&["not", "null"]) {
                column.required = true;
            } else if at.eat(&["unique"]) {
                if column.key == Constraint::None {
                    column.key = Constraint::Unique;
                }
            } else if at.eat(&["references"]) && column.reference.is_none() {
                let parent = relation(at)?;
                let mut key = Steps::new(at.group()?.ok_or(Reason::UnknownForm)?);
                let field = identifier(&mut key)?;
                alter::end(&key)?;
                column.reference = Some((parent, field));
            } else if !at.eat(&["null"]) {
                return Err(Reason::UnknownForm);
            }
        }
        Ok(column)
    }
}
