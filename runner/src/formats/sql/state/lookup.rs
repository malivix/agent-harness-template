//! Candidate leading keys, without a cost or selectivity estimate.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{
    Constraint, FieldId, Place, Reason, Relation, Schema, SqlFinding, SqlStatement, Table, Work,
    index::Method,
};
mod query;

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct Pair {
    field: FieldId,
    query: Option<Occurrence>,
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Occurrence {
    path: Arc<std::path::Path>,
    text: Arc<str>,
    position: usize,
}

#[derive(Default)]
struct Paths {
    ordered: BTreeSet<String>,
    hash: BTreeSet<String>,
    partial: BTreeSet<String>,
}

impl Paths {
    fn new(table: &Table) -> Self {
        let mut keys = Self::default();
        for (field, column) in &table.columns {
            if column.key != Constraint::None {
                keys.ordered.insert(field.clone());
            }
        }
        for index in table.indexes.values() {
            let set = if index.scope.predicate.is_some() {
                &mut keys.partial
            } else if index.scope.method == Method::Hash {
                &mut keys.hash
            } else {
                &mut keys.ordered
            };
            if let Some(first) = index.keys.first() {
                set.insert(first.name.clone());
            }
        }
        keys
    }
    fn supported(&self, filters: &[(String, bool)]) -> Result<bool, Reason> {
        let mut partial = false;
        for (name, equal) in filters {
            if self.ordered.contains(name) || (*equal && self.hash.contains(name)) {
                return Ok(true);
            }
            partial |= self.partial.contains(name);
        }
        if partial {
            return Err(Reason::UnknownForm);
        }
        Ok(false)
    }
}

#[derive(Default)]
struct Seen {
    examined: u64,
    hits: Vec<SqlFinding<Pair>>,
}

impl Seen {
    fn record(
        &mut self,
        relation: &Relation,
        field: &str,
        identity: Pair,
        place: Place,
    ) -> Result<(), Reason> {
        let key = format!("{}.{field}", table_name(relation)?);
        if field.contains('.') || field.chars().any(char::is_control) {
            return Err(Reason::UnknownForm);
        }
        self.hits.push(SqlFinding {
            identity,
            place: place.named(&key),
            message: format!(
                "No matching leading index column for {key}. Check the query plan and table size."
            ),
        });
        Ok(())
    }

    fn references(
        &mut self,
        live: &BTreeSet<&FieldId>,
        relation: &Relation,
        table: &Table,
        keys: &Paths,
    ) -> Result<(), Reason> {
        for (name, field) in &table.columns {
            if field.reference.is_some() {
                if !live.contains(&field.original) {
                    return Err(Reason::UnknownForm);
                }
                self.examined += 1;
                if !keys.supported(&[(name.clone(), true)])? {
                    let id = Pair {
                        field: field.original.clone(),
                        query: None,
                    };
                    self.record(relation, name, id, field.source.clone())?;
                }
            }
        }
        Ok(())
    }
}

fn table_name(relation: &Relation) -> Result<String, Reason> {
    let valid = |part: &str| !part.contains('.') && !part.chars().any(char::is_control);
    if !valid(&relation.name) || relation.schema.as_deref().is_some_and(|s| !valid(s)) {
        return Err(Reason::UnknownForm);
    }
    Ok(match &relation.schema {
        Some(schema) => format!("{schema}.{}", relation.name),
        None => relation.name.clone(),
    })
}

pub(crate) fn unindexed(
    migrations: &[&SqlStatement],
    queries: &[&SqlStatement],
    small: &BTreeSet<&str>,
    work: &Work,
) -> Result<(u64, Vec<SqlFinding<Pair>>), Reason> {
    let mut schema = Schema::default();
    for statement in migrations {
        schema.apply(statement, work)?;
    }
    let live = foreign_keys(&schema);
    let mut paths = BTreeMap::new();
    let mut seen = Seen::default();
    for (name, table) in &schema.tables {
        work.draw((table.columns.len() + table.indexes.len()) as u64)?;
        if !small.contains(table_name(name)?.as_str()) {
            let keys = Paths::new(table);
            seen.references(&live, name, table, &keys)?;
            paths.insert(name, keys);
        }
    }
    let mut copies = BTreeMap::new();
    for statement in queries {
        work.draw(1 + statement.text.len() as u64)?;
        let text: Arc<str> = Arc::from(statement.text.as_str());
        let position = copies
            .entry((statement.path.as_ref(), statement.text.as_str()))
            .or_insert(0_usize);
        *position += 1;
        for target in query::read(&statement.text)? {
            let relation = &target.table;
            let table = schema.tables.get(relation).ok_or(Reason::UnknownForm)?;
            let Some((first, _)) = target.filters.first() else {
                continue;
            };
            if target
                .filters
                .iter()
                .any(|(name, _)| !table.columns.contains_key(name))
            {
                return Err(Reason::UnknownForm);
            }
            seen.examined += 1;
            if let Some(keys) = paths.get(relation)
                && !keys.supported(&target.filters)?
            {
                let place = Place::lines(&statement.path, statement.lines);
                let identity = Pair {
                    field: table.columns[first].original.clone(),
                    query: Some(Occurrence {
                        path: Arc::clone(&statement.path),
                        text: Arc::clone(&text),
                        position: *position,
                    }),
                };
                seen.record(relation, first, identity, place)?;
            }
        }
    }
    Ok((seen.examined, seen.hits))
}

fn foreign_keys(schema: &Schema) -> BTreeSet<&FieldId> {
    if schema.references.is_empty() {
        return BTreeSet::new();
    }
    let present: BTreeSet<_> = schema
        .tables
        .values()
        .flat_map(|t| t.columns.values().map(|c| &c.original))
        .collect();
    schema
        .references
        .iter()
        .filter_map(|(child, parent)| present.contains(parent).then_some(child))
        .collect()
}
