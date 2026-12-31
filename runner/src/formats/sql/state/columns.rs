//! Return current fields with stable identities through a rename.

use super::{Place, Reason, Relation, Schema, SqlStatement, Work};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct FieldId(pub(super) Relation, pub(super) String, pub(super) usize);

impl FieldId {
    // Keep an old identity through a rename. A later addition with the
    // original spelling must not inherit that column's evidence.
    pub(super) fn record(&mut self, generations: &mut std::collections::BTreeMap<String, usize>) {
        let current = generations.entry(self.1.clone()).or_default();
        *current += 1;
        self.2 = *current;
    }
}

pub(crate) struct Field {
    pub(crate) identity: FieldId,
    pub(crate) source: Place,
    pub(crate) qualified: String,
    pub(crate) name: String,
}

pub(crate) fn schema_columns(
    statements: &[&SqlStatement],
    work: &Work,
) -> Result<Vec<Field>, Reason> {
    let mut schema = Schema::default();
    for statement in statements {
        schema.apply(statement, work)?;
    }
    let mut fields = Vec::new();
    for (relation, table) in schema.tables {
        let table_name = match relation.schema {
            Some(namespace) => format!("{}.{}", part(&namespace)?, part(&relation.name)?),
            None => part(&relation.name)?.to_owned(),
        };
        work.draw(table.columns.len() as u64)?;
        for (name, column) in table.columns {
            fields.push(Field {
                identity: column.original,
                source: column.source,
                qualified: format!("{table_name}.{}", part(&name)?),
                name,
            });
        }
    }
    Ok(fields)
}

// Dots and colons separate declaration components. Don't let a quoted
// identifier consume the separator and claim another field's declaration.
fn part(text: &str) -> Result<&str, Reason> {
    if text.contains(['.', ':']) || text.chars().any(char::is_control) {
        return Err(Reason::UnknownForm);
    }
    Ok(text)
}
