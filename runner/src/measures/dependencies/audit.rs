//! Match Cargo Vet records to the locked versions beside them, without invoking Cargo.
mod records;

use super::compare::{
    Column::{Informational, Marked},
    Readings, compare,
};
use super::{Answers, MeasureId, Reason, View};
use crate::engine::answer::Gap;
use crate::engine::facts::SideSet;
use crate::formats::Formats;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("audited-dependencies");

fn read_side(
    view: &View<'_>,
    out: &mut Answers<'_>,
    side: SideSet,
    formats: &Formats,
    today: &str,
) -> Result<Readings, Gap> {
    let mut files = HashMap::new();
    for (id, file) in view.sources().numbered() {
        view.work().draw(1).map_err(Gap::whole)?;
        if file.side.has(side)
            && (file.path.ends_with("Cargo.lock")
                || file.path.ends_with("supply-chain/config.toml")
                || file.path.ends_with("supply-chain/audits.toml"))
        {
            files.insert(file.path.as_ref(), (id, file));
        }
    }
    let mut readings = Readings::new();
    let mut read = |path: &Path| {
        let &(id, file) = files.get(path).ok_or(Reason::PartUnread)?;
        if file.size > crate::engine::Limits::FILE_BYTES as u64 {
            return Err(Reason::TooLarge);
        }
        let text = view.read_text(file)?;
        out.inspected(ROW, side, id);
        Ok::<_, Reason>(text)
    };
    for gap in &formats.gaps {
        if gap.path.ends_with("Cargo.lock") {
            readings.insert(Arc::clone(&gap.path), Err(gap.reason));
        }
    }
    for lock in &formats.locks {
        view.work().draw(1).map_err(Gap::whole)?;
        if !lock.path.ends_with("Cargo.lock") {
            continue;
        }
        let mut check = || {
            let folder = lock
                .path
                .parent()
                .ok_or(Reason::UnknownForm)?
                .join("supply-chain");
            crate::formats::inventory_cargo(&read(&lock.path)?)?;
            let config = read(&folder.join("config.toml"))?;
            let audits = read(&folder.join("audits.toml"))?;
            records::measure(lock, &config, &audits, today, view.work())
        };
        readings.insert(Arc::clone(&lock.path), check());
    }
    Ok(readings)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let stamp = crate::clock::utc_time(crate::clock::now());
    compare(
        view,
        out,
        ROW,
        [Marked("exemptions"), Informational("audited")],
        |out, side, data| read_side(view, out, side, data, &stamp[..10]),
    )
}
