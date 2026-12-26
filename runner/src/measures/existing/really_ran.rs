//! The row `checks-really-ran`: a step that did not read all of its files is no pass.
//!
//! A program that does not say how much it should have read leaves the row open.

use std::path::Path;
use std::sync::Arc;

use crate::engine::answer::{Gap, Reason};
use crate::measures::{Answers, MeasureId, View};
use crate::record::StepState;

pub(super) const ROW: MeasureId = MeasureId("checks-really-ran");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let steps = &view.runs().map_err(Gap::whole)?.steps;
    out.looked(ROW, steps.len() as u64);
    // A step without inputs has nothing to leave out.
    for step in steps.iter().filter(|step| step.state != StepState::Skipped) {
        let mut open = |path: &Path, reason| {
            out.unknown(ROW, Gap::file(&Arc::from(path), reason));
        };
        let named = step
            .unread
            .iter()
            .filter(|path| !path.as_os_str().is_empty());
        let named = named.map(|path| open(path, Reason::PartUnread)).count();
        let missed = step.expected.map(|all| all.saturating_sub(step.examined));
        let reason = match missed {
            _ if step.state == StepState::Unknown => Reason::PartUnread,
            None => Reason::NotReported,
            Some(missed) if missed > named as u64 || named < step.unread.len() => {
                Reason::PartUnread
            }
            Some(_) => continue,
        };
        // The gap names the step: what it left out has no name.
        open(Path::new(&step.step), reason);
    }
    Ok(())
}
