//! The row `generated-equal-source`: each file that `harness sync` writes is what it would write
//! now. A part that it leaves to the project is taken over, so an edit there is no finding.

use std::path::{Path, PathBuf};

use super::{fault, whole_file};
use crate::checks::generated_drift::drift_words;
use crate::engine::answer::{Finding, Gap};
use crate::measures::{Answers, MeasureId, View};
use crate::{policy, sync};

pub(super) const ROW: MeasureId = MeasureId("generated-equal-source");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let sources = view.sources();
    let root = &sources.root;
    if !root.join(policy::FILE).is_file() {
        return Ok(());
    }
    // As the check does: keys that need trust come from the merge base.
    let bases = sources.change.bases.as_deref().unwrap_or_default();
    let rendered = sync::render_held(root, bases.first().map(String::as_str))
        .map_err(|error| fault(Path::new(policy::FILE), &error))?;
    out.looked(ROW, rendered.outputs.len() as u64);
    for path in sync::drift(root, &rendered.outputs) {
        let words = drift_words(&path);
        let place = whole_file(&PathBuf::from(path).into());
        out.finding(ROW, Finding::new(place, words));
    }
    Ok(())
}
