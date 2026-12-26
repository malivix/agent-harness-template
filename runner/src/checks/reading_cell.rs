//! The `ReadingCell` type.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::SharedReading;
use crate::engine::answer::Reason;
use crate::engine::facts::{FactGroup, FactSet, SideSet, SourceSet};
use crate::engine::{self, Checkout, Limits, ReadPlan, Work};
use crate::exit::HarnessError;
use crate::formats::{self, FormatKind, Formats};
use crate::measures::Unit;

/// The reading of the engine, for all checks of a run. It is made when the first check asks.
///
/// What is read is fixed when the cell is made, so the answer does not depend on which check asks
/// first. It has no deadline: a check that can stop a change shares it with the report, and on a
/// slow machine both must see the same. Only joins and units of the report have one.
#[derive(Debug)]
pub struct ReadingCell {
    root: PathBuf,
    target: Option<String>,
    needs: FactSet,
    units: Vec<&'static dyn Unit>,
    made: OnceLock<Result<SharedReading, String>>,
}

impl ReadingCell {
    /// A cell for the checkout at `root`. `target` is as for [`engine::sources`]. `needs` and
    /// `units` are those of all rows that are due in this run.
    #[must_use]
    pub fn new(
        root: PathBuf,
        target: Option<String>,
        needs: FactSet,
        units: Vec<&'static dyn Unit>,
    ) -> Self {
        Self {
            root,
            target,
            needs,
            units,
            made: OnceLock::new(),
        }
    }

    /// A cell for a run in which no row is due: only the head is read, and no unit writes notes.
    #[must_use]
    pub fn without_rows(root: &Path) -> Self {
        Self::new(root.to_path_buf(), None, FactSet::default(), Vec::new())
    }

    /// The reading. The first caller makes it, and a fault stays for the run.
    ///
    /// # Errors
    ///
    /// The fault in words.
    pub fn get(&self) -> Result<&SharedReading, String> {
        let made = self.made.get_or_init(|| self.make());
        made.as_ref().map_err(Clone::clone)
    }

    fn make(&self) -> Result<SharedReading, String> {
        let words = |error: HarnessError| error.to_string();
        let limits = Limits::gate();
        let set =
            Arc::new(engine::sources(&self.root, self.target.as_deref(), &limits).map_err(words)?);
        let bytes = Checkout::open(&set).map_err(words)?;
        let work = work_for(&set, &limits);
        let head = formats::read_side(&set, SideSet::HEAD, &bytes, &work);
        let base_formats = self.base_formats(&set, &bytes, &limits);
        let bases = base_formats.iter().flatten();
        let settings = std::iter::once(&head)
            .chain(bases)
            .map(|formats| formats::project_settings(formats, &set))
            .collect();
        let plan = ReadPlan {
            units: &self.units,
            needs: self.needs,
            settings,
        };
        let mut reading = engine::read(&set, &bytes, plan, &limits)
            .map_err(|reason| format!("the source files were not read: {reason}"))?;
        // Last of all, so that no byte of the run was read after it.
        reading
            .gaps
            .add(engine::changed_since(&set).map_err(words)?);
        Ok(SharedReading {
            reading,
            bytes,
            formats: head,
            base_formats,
        })
    }

    fn base_formats(
        &self,
        set: &SourceSet,
        bytes: &Checkout,
        limits: &Limits,
    ) -> Result<Vec<Formats>, Reason> {
        if !self.needs.has(FactGroup::Base) {
            return Err(Reason::UndeclaredFact);
        }
        let bases = set.change.bases.as_ref().map_err(|reason| *reason)?;
        let read = |position| {
            let work = work_for(set, limits);
            formats::read_side(set, SideSet::base(position), bytes, &work)
        };
        Ok((0..bases.len()).map(read).collect())
    }
}

/// The work for the formats of one side. It depends on the files and not on a clock.
fn work_for(set: &SourceSet, limits: &Limits) -> Work {
    let files = set.files.iter();
    let sizes = files.filter(|file| FormatKind::of(&file.path).is_some());
    let bytes = sizes.fold(0_u64, |sum, file| sum.saturating_add(file.size));
    let steps = bytes.saturating_mul(limits.steps_per_token);
    Work::new(steps, None, FactSet::ALL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_is_found_once_and_stays() {
        let root = PathBuf::from("no-such-folder");
        let cell = ReadingCell::new(root, None, FactSet::ALL, Vec::new());
        let first = cell.get().unwrap_err();
        assert_ne!(first, "");
        assert_eq!(cell.get().unwrap_err(), first);
        assert!(cell.made.get().is_some(), "the second call made nothing");
    }
}
