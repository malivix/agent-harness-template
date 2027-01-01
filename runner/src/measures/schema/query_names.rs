//! Without a test database, only flag unresolved simple names. This is
//! always a partial answer, including when every observed name exists.
use super::{Answers, BTreeSet, MeasureId, Reason, SqlFinding, View, compare};
use crate::engine::answer::Place;
use crate::formats::{SqlKind, schema_columns};

pub(in crate::measures) fn query_names(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
) -> Result<(), Reason> {
    if view.declared()?.databases.len() != 1 {
        return Err(Reason::NothingDeclared);
    }
    compare(view, out, row, |_, migrations, queries| {
        let fields = schema_columns(migrations, view.work())?;
        let mut names = BTreeSet::new();
        for field in fields {
            view.work().draw(field.qualified.len() as u64)?;
            names.insert(field.qualified);
        }
        let mut hits = Vec::new();
        // An earlier statement can create a temporary table or view.
        let mut local = BTreeSet::new();
        for query in queries {
            view.work().draw(query.text.len() as u64)?;
            if query.kind != SqlKind::Select {
                local.insert(&query.path);
            }
        }
        let mut examined = 0;
        for query in queries {
            if local.contains(&query.path) {
                continue;
            }
            let mut words = query.text.split_whitespace();
            let (Some(_), Some(column), Some(from), Some(table), None) = (
                words.next(),
                words.next(),
                words.next(),
                words.next(),
                words.next(),
            ) else {
                continue;
            };
            let simple = |word: &str| {
                word.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    && word
                        .as_bytes()
                        .first()
                        .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
            };
            if !from.eq_ignore_ascii_case("from")
                || !simple(column)
                || !simple(table)
                || query.columns.len() != 1
                || query.tables.len() != 1
            {
                continue;
            }
            let key = format!("{table}.{column}").to_ascii_lowercase();
            examined += 1;
            if !names.contains(&key) {
                hits.push(SqlFinding {
                    identity: (std::sync::Arc::clone(&query.path), key.clone()),
                    place: Place::lines(&query.path, query.lines).named(&key),
                    message: format!("Only names were checked. The migrations do not show {key}."),
                });
            }
        }
        Ok((examined, hits))
    })
}
