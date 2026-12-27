//! The `ProjectFacts` type.

use std::path::Path;

use super::measures::is_due;
use crate::config::declared::Declared;
use crate::config::measures as settings;
use crate::engine::answer::Reason;
use crate::engine::facts::{FactGroup, SourceSet};
use crate::exit::HarnessError;
use crate::ledger;
use crate::ledger::task::{self, Task};
use crate::ledger::verdicts::{self, Mark};
use crate::measures::{Catalog, RunWhen};

/// What a run knows about its project beside the source files.
#[derive(Debug)]
pub struct ProjectFacts {
    /// The catalog with the levels, limits and runs of the project.
    pub catalog: Catalog,
    /// Why `harness/measures.toml` does not count. Then the catalog holds as it is.
    pub fault: Option<String>,
    /// What people and reviewers said about findings. CI has no ledger.
    pub marks: Result<Vec<Mark>, Reason>,
    /// What the project declares, when a due row asks for it.
    pub declared: Result<Declared, Reason>,
    /// The same at each merge base.
    pub base_declared: Result<Vec<Declared>, Reason>,
    /// The task, when a due row asks for it.
    pub task: Result<Task, Reason>,
}

impl ProjectFacts {
    /// Reads them for the rows that are due in the run `when`.
    ///
    /// # Errors
    ///
    /// When the catalog in the runner is broken. All other faults are reasons of the rows.
    pub(super) fn read(set: &SourceSet, when: RunWhen) -> Result<Self, HarnessError> {
        let root = &set.root;
        let bases: Vec<String> = match &set.change.bases {
            Ok(bases) => bases.iter().map(ToString::to_string).collect(),
            Err(_) => Vec::new(),
        };
        let (own, fault) = match settings::load(root, &bases) {
            Ok(own) => (own, None),
            Err(error) => (
                settings::MeasureSettings::default(),
                Some(error.to_string()),
            ),
        };
        let marks = if when == RunWhen::Verify {
            verdicts::read(&ledger::root_for(root)).map_err(|_error| Reason::Unreadable)
        } else {
            Err(Reason::NothingDeclared)
        };
        let known = marks.as_deref().unwrap_or_default();
        let catalog = Catalog::load()?.of_project(&own, known);
        let is_needed = |group| {
            let mut rows = catalog.rows().iter();
            rows.any(|row| is_due(row, when) && row.facts.has(group))
        };
        let needs_declared = is_needed(FactGroup::Declared);
        let declared = if needs_declared {
            read_declared(root, &bases)
        } else {
            Err(Reason::UndeclaredFact)
        };
        let base_declared = match &set.change.bases {
            _ if !needs_declared => Err(Reason::UndeclaredFact),
            Err(reason) => Err(*reason),
            Ok(_) => {
                let old = bases.iter().map(|base| Declared::load_at(root, base));
                let old: Result<Vec<_>, _> = old.collect();
                old.map_err(|error| reason_of(&error))
            }
        };
        let task = if is_needed(FactGroup::Task) {
            let task = task::task(root).map_err(|_error| Reason::Unreadable);
            task.and_then(|task| task.ok_or(Reason::NoTaskText))
        } else {
            Err(Reason::UndeclaredFact)
        };
        Ok(Self {
            catalog,
            fault,
            marks,
            declared,
            base_declared,
            task,
        })
    }
}

fn read_declared(root: &Path, bases: &[String]) -> Result<Declared, Reason> {
    Declared::load(root, bases).map_err(|error| reason_of(&error))
}

fn reason_of(error: &HarnessError) -> Reason {
    match error {
        HarnessError::Config { .. } => Reason::UnknownForm,
        HarnessError::Environment { .. }
        | HarnessError::Usage(_)
        | HarnessError::PendingCopy(_)
        | HarnessError::Unmet(_) => Reason::Unreadable,
    }
}
