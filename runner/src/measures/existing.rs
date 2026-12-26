//! The unit `existing`: checks that ran before the engine, as rows of the catalog. Its rows stand
//! in `measures/existing.toml`.
//!
//! The rules themselves stay in the checks. Here they only get the files and the commits of the
//! engine, and a doubt becomes a gap.

mod commits;
mod generated;
mod instructions;
mod old_file;
mod protected;
mod really_ran;
mod secrets;

use std::path::Path;
use std::sync::Arc;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::config::project::{self, Project};
use crate::engine::answer::{Gap, Place, Reason};
use crate::engine::facts::{FileLook, SideSet, SourceFile};
use crate::exit::HarnessError;

/// The unit.
pub(super) const UNIT: Existing = Existing;

/// Answers the six rows.
#[derive(Clone, Copy, Debug)]
pub(super) struct Existing;

/// One row: its name and its answer. An error of a row is a gap of that row alone.
type Answer = fn(&View<'_>, &mut Answers<'_>) -> Result<(), Gap>;

const ROWS: &[(MeasureId, Answer)] = &[
    (really_ran::ROW, really_ran::answer),
    (protected::ROW, protected::answer),
    (generated::ROW, generated::answer),
    (instructions::ROW, instructions::answer),
    (commits::ROW, commits::answer),
    (secrets::ROW, secrets::answer),
];

impl Unit for Existing {
    fn name(&self) -> UnitName {
        UnitName("existing")
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &(row, answer) in ROWS {
            if !out.is_due(row) {
                continue;
            }
            out.looked(row, 0);
            if let Err(gap) = answer(view, out) {
                out.unknown(row, gap);
            }
        }
        Ok(())
    }
}

/// The settings that judge the change: those at its first merge base. A fault in the ones of the
/// change is told as well.
fn settings(view: &View<'_>) -> Result<Project, Gap> {
    let root = &view.sources().root;
    let broken = |error| fault(Path::new(project::FILE), &error);
    let head = Project::load(root).map_err(broken)?;
    let base = view.sources().change.bases.as_ref().ok();
    let base = base.and_then(|bases| bases.first()).map(String::as_str);
    Project::load_trusted(root, base, &head).map_err(broken)
}

/// The gap for a file of settings that a check could not use.
fn fault(path: &Path, error: &HarnessError) -> Gap {
    let reason = if matches!(error, HarnessError::Config { .. }) {
        Reason::UnknownForm
    } else {
        Reason::Unreadable
    };
    Gap::file(&path.into(), reason)
}

/// The bytes of a file of the head. `None` when it is gone from the checkout, and for a link,
/// whose target stands elsewhere.
fn text_now(view: &View<'_>, file: &SourceFile) -> Result<Option<Vec<u8>>, Gap> {
    let is_none = match file.look {
        FileLook::Absent => !file.hidden,
        FileLook::There(stamp) => !stamp.is_regular,
        FileLook::Refused | FileLook::Unknown => false,
    };
    if is_none {
        return Ok(None);
    }
    text(view, file).map(Some)
}

fn text(view: &View<'_>, file: &SourceFile) -> Result<Vec<u8>, Gap> {
    let mut text = Vec::new();
    let read = view.bytes().read(file, &mut text);
    read.map_err(|reason| Gap::file(&file.path, reason))?;
    Ok(text)
}

/// The version of `path` on `side`. The files are sorted by path.
fn file_at<'a>(view: &View<'a>, path: &Path, side: SideSet) -> Option<&'a SourceFile> {
    let files = &view.sources().files;
    let start = files.partition_point(|file| &*file.path < path);
    let same = files[start..].iter().take_while(|file| &*file.path == path);
    same.into_iter().find(|file| file.side.has(side))
}

fn whole_file(path: &Arc<Path>) -> Place {
    Place {
        path: Some(Arc::clone(path)),
        ..Place::project()
    }
}

#[cfg(test)]
mod tests;
