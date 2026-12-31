//! A free-standing query needs an unambiguous schema.

use super::{Answers, MeasureId, Reason, View, compare};
use crate::formats::unindexed;

pub(super) const ROW: MeasureId = MeasureId("filter-without-index");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let settings = view.declared()?;
    if settings.databases.len() > 1 {
        return Err(Reason::UnknownForm);
    }
    view.work().draw(settings.small_tables.len() as u64)?;
    compare(view, out, ROW, |db, sql, queries| {
        let small = settings
            .small_tables
            .iter()
            .filter(|item| item.database == db.name)
            .map(|item| item.table.as_str())
            .collect();
        unindexed(sql, queries, &small, view.work())
    })
}
