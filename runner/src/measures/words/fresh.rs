//! What the changed files have now and did not have before.

use super::super::changed::{Pool, change_of, changed};
use super::super::{Answers, MeasureId, View};
use crate::engine::Project;
use crate::engine::answer::{Finding, LineRange, Place, Reason};
use crate::engine::facts::{FileRecord, SourceFile};

/// Something that a row found in one version of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub(super) lines: LineRange,
    pub(super) name: String,
    /// Two with the same name and text are the same thing, wherever they stand.
    pub(super) text: String,
}

/// The name and the text.
pub(super) type Key = (String, String);

impl Seen {
    pub(super) fn key(self) -> Key {
        (self.name, self.text)
    }
}

/// What a row finds in a file.
pub(super) type Find = dyn Fn(&Project, &FileRecord) -> Vec<Seen>;

/// Reports what `find` sees in the changed files of the head. What a merge base had anywhere in
/// the changed files is old, so code that only moved is not new.
pub(super) fn report(
    view: &View<'_>,
    row: MeasureId,
    find: &Find,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    if !out.is_due(row) {
        return Ok(());
    }
    let mut pools = Vec::new();
    for base in view.bases()? {
        let mut pool = Pool::new();
        for (_, record) in changed(view, base) {
            view.work().draw(u64::from(record.tokens))?;
            for one in find(base, record) {
                pool.add(one.key());
            }
        }
        pools.push(pool);
    }
    let mut here = Vec::new();
    for (file, record) in changed(view, view.head()) {
        view.work().draw(u64::from(record.tokens))?;
        for one in find(view.head(), record) {
            let place = Place::lines(&file.path, LineRange::one(one.lines.first));
            here.push((is_added(view, file, one.lines), place, one));
        }
    }
    settle(here, &mut pools, |finding| out.finding(row, finding));
    Ok(())
}

/// True when the change wrote one of the lines.
fn is_added(view: &View<'_>, file: &SourceFile, lines: LineRange) -> bool {
    change_of(view.sources(), &file.path).is_none_or(|change| change.touches(lines))
}

/// Gives each thing its partners in `pools`. One on a line that the change left alone takes its
/// partner before a new one can.
pub(super) fn settle(
    mut here: Vec<(bool, Place, Seen)>,
    pools: &mut [Pool<Key>],
    mut out: impl FnMut(Finding),
) {
    here.sort_by_key(|(is_added, ..)| *is_added);
    for (_, place, one) in here {
        let key = one.key();
        let at_base = pools.iter_mut().map(|pool| pool.take(&key)).collect();
        let mut finding = Finding::new(place.named(&key.0), key.1);
        finding.at_base = at_base;
        out(finding);
    }
}
