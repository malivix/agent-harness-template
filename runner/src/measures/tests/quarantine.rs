//! The row `tests-in-quarantine`: a test whose result never counts, without a day on which that ends.

use super::facts::{ALWAYS, SKIP, files};
use super::reader::Role;
use super::{Answers, MeasureId, View};
use crate::clock::utc_time;
use crate::config::declared::Allowed;
use crate::engine::answer::{Finding, LineRange, Place, Reason};

pub(super) const ROW: MeasureId = MeasureId("tests-in-quarantine");

/// `now` is in seconds since 1970. An entry `[[allow]]` in `harness/declared.toml` with the name or
/// the file of the test gives the reason and the last day.
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, now: u64) -> Result<(), Reason> {
    let entries = view.declared()?.allowed.iter();
    let entries: Vec<&Allowed> = entries.filter(|own| own.row == ROW.0).collect();
    let today = utc_time(now);
    let all = files(view, view.head().records())?;
    out.looked(ROW, all.iter().map(|own| own.tests).sum());
    for own in all.iter().filter(|own| own.file.class.may_get_finding()) {
        // A helper that skips runs in some tests only.
        for block in own
            .blocks
            .iter()
            .filter(|own| own.role == Role::Test || own.role == Role::Group)
        {
            let Some(mark) = block.of(SKIP).find(|note| note.value == ALWAYS) else {
                continue;
            };
            view.work().draw(1 + entries.len() as u64)?;
            let name = view.head().name(block.name);
            let mut of_it = entries.iter().filter(|entry| {
                entry.place == name || own.file.path.to_str() == Some(&*entry.place)
            });
            // Days of the form `YYYY-MM-DD` have the order of their texts.
            let is_open = |entry: &&&Allowed| {
                let until = entry.until.as_deref();
                until.is_some_and(|until| until.len() == 10 && *until >= today[..10])
            };
            if of_it.clone().any(|entry| is_open(&entry)) {
                continue;
            }
            let why = match of_it.next().map(|entry| &entry.until) {
                Some(Some(until)) => format!("which was allowed until {until}"),
                Some(None) => "and its entry has no last day".to_owned(),
                None => "and no entry says until when".to_owned(),
            };
            let mark_text = mark.name.map_or("", |text| view.head().name(text));
            let place = Place::lines(&own.file.path, LineRange::one(mark.line)).named(name);
            let text = format!("its result does not count because of `{mark_text}`, {why}");
            out.finding(ROW, Finding::new(place, text));
        }
    }
    Ok(())
}
