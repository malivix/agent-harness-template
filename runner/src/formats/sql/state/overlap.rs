//! Equal prefixes are adjacent after sorting by predicate and ordered keys.

use super::{Reason, Relation, Schema, SqlStatement, index::Key};
use crate::engine::{Work, answer::Place};

/// Compare the definition when created, even if a later migration
/// renames the table, a key or an included column.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Identity {
    pub(super) table: Relation,
    pub(super) keys: Vec<Key>,
    pub(super) scope: super::index::Scope,
    pub(super) name: String,
}

#[derive(Debug)]
pub(crate) struct SqlFinding<T> {
    pub(crate) identity: T,
    pub(crate) place: Place,
    pub(crate) message: String,
}

pub(crate) fn overlaps(
    statements: &[&SqlStatement],
    work: &Work,
) -> Result<(u64, Vec<SqlFinding<Identity>>), Reason> {
    let mut schema = Schema::default();
    for statement in statements {
        schema.apply(statement, work)?;
    }
    let mut examined = 0;
    let mut found = Vec::new();
    for data in schema.tables.into_values() {
        let count = data.indexes.len();
        examined += count as u64;
        work.draw(
            (count as u64).saturating_mul(1 + u64::from(count.checked_ilog2().unwrap_or(0))),
        )?;
        let mut keys: Vec<_> = data.indexes.iter().filter(|(_, idx)| !idx.unique).collect();
        // For identical keys report the last addition and keep the first
        // definition as the representative for any longer prefix.
        keys.sort_unstable_by_key(|(_, index)| {
            (&index.scope, &index.keys, std::cmp::Reverse(index.created))
        });
        for pair in keys.windows(2) {
            let (name, shorter) = pair[0];
            let (other, longer) = pair[1];
            if shorter.scope != longer.scope || !longer.keys.starts_with(&shorter.keys) {
                continue;
            }
            let message = format!(
                "Index {name} has the same leading columns as {other}. Check query plans before removing either index."
            );
            found.push(SqlFinding {
                identity: shorter.original.clone(),
                place: shorter.place.clone(),
                message,
            });
        }
    }
    Ok((examined, found))
}
