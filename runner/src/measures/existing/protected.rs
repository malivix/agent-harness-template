//! The row `protected-files-changed`: each changed file that the rules at the merge base protect,
//! by its new or by its old name.

use std::path::Path;

use super::{fault, settings, whole_file};
use crate::checks::protected_diff::ProtectedPaths;
use crate::engine::answer::{Finding, Gap, Reason};
use crate::measures::{Answers, MeasureId, View};
use crate::policy;
use crate::walk::path_text;

pub(super) const ROW: MeasureId = MeasureId("protected-files-changed");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let change = view.change().map_err(Gap::whole)?;
    let bases = change
        .bases
        .as_ref()
        .map_err(|&reason| Gap::whole(reason))?;
    let base = bases
        .first()
        .ok_or_else(|| Gap::whole(Reason::NoMergeBase))?;
    let trusted = settings(view)?;
    let rules = ProtectedPaths::at(&view.sources().root, base, &trusted)
        .map_err(|error| fault(Path::new(policy::FILE), &error))?;
    out.looked(ROW, change.files.len() as u64);
    for file in &change.files {
        let old = file.old_path.as_deref().filter(|old| rules.has(old));
        let text = match old {
            Some(old) => format!("a protected file, before {}", path_text(old)),
            None if rules.has(&file.path) => "a protected file".to_owned(),
            None => continue,
        };
        out.finding(ROW, Finding::new(whole_file(&file.path), text));
    }
    Ok(())
}
