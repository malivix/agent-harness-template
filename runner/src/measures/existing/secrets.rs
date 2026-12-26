//! The row `new-secrets`: a value in the form of a provider, or a file of keys, that the change
//! adds.

use std::path::Path;

use super::old_file::OldFile;
use super::{file_at, settings, text_now, whole_file};
use crate::checks::secrets::{Excuses, SecretReader};
use crate::engine::answer::{Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::SideSet;
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("new-secrets");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let change = view.change().map_err(Gap::whole)?;
    // Without a base nobody knows which files changed.
    if let Err(reason) = change.bases {
        return Err(Gap::whole(reason));
    }
    let reader = SecretReader::new().map_err(|_error| Gap::whole(Reason::ToolFailed))?;
    let commits = &settings(view)?.commits;
    let excuses = Excuses::of(
        change.commits.iter().map(|commit| &*commit.message),
        commits,
    );
    for changed in &change.files {
        let Some(file) = file_at(view, &changed.path, SideSet::HEAD) else {
            continue;
        };
        let bytes = match text_now(view, file) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(gap) => {
                out.unknown(ROW, gap);
                continue;
            }
        };
        out.looked(ROW, 1);
        let found = reader.read(&changed.path, &bytes);
        // The step `secrets` shows what a trailer calls a false alarm, with its reason.
        if found.is_empty() || excuses.cover(&changed.path) {
            continue;
        }
        let old = OldFile::all(view, &changed.path);
        for secret in found {
            let place = match secret.line {
                Some(line) => Place::lines(&changed.path, LineRange::one(line)),
                None => whole_file(&changed.path),
            };
            let mut finding = Finding::new(place, secret.what.clone());
            let is_there = |path: &Path, text: &[u8]| secret.stands_in(path, text);
            finding.at_base = old.iter().map(|old| old.has(is_there)).collect();
            out.finding(ROW, finding);
        }
    }
    Ok(())
}
