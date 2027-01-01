//! Match only column names and project declarations. No table data is read.

use std::collections::HashMap;

use super::{Answers, MeasureId, Reason, SqlFinding, View, compare};
use crate::formats::schema_columns;

pub(super) const ROW: MeasureId = MeasureId("personal-columns-without-purpose");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let declarations = view.declared()?;
    let single = declarations.databases.len() == 1;
    let mut rules = HashMap::new();
    for entry in &declarations.personal {
        view.work()
            .draw(1 + entry.field.len() as u64 + entry.purpose.len() as u64)?;
        let complete = !entry.purpose.trim().is_empty() && entry.keep_days.is_some();
        let prior = rules.entry(entry.field.as_str()).or_insert(true);
        *prior &= complete;
    }
    compare(view, out, ROW, |db, sql, _| {
        let columns = schema_columns(sql, view.work())?;
        let examined = columns.len() as u64;
        let mut hits = Vec::new();
        for field in columns {
            view.work()
                .draw((db.name.len() + field.qualified.len()) as u64)?;
            let scoped = format!("{}:{}", db.name, field.qualified);
            let coverage = rules.get(scoped.as_str()).or_else(|| {
                if single {
                    rules.get(field.qualified.as_str())
                } else {
                    None
                }
            });
            if coverage == Some(&true) || (coverage.is_none() && !personal(&field.name)) {
                continue;
            }
            let name = if single { field.qualified } else { scoped };
            hits.push(SqlFinding {
                identity: field.identity,
                place: field.source.named(&name),
                message: format!("Record a purpose and retention period for {name}."),
            });
        }
        Ok((examined, hits))
    })
}

fn personal(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "email"
            | "email_address"
            | "phone"
            | "phone_number"
            | "birth_date"
            | "date_of_birth"
            | "full_name"
            | "home_address"
            | "ip_address"
    )
}
