//! Per-unit runs of a monorepo (design D-4).
//!
//! With `[workspace] layout = "monorepo"`, a program step with `scope = "changed-units"` whose
//! arguments hold `{packages}` runs once per changed unit, as the row `<step>@<unit>`. Each run's
//! `{packages}` renders that one unit through `[repo] package_arg` (`{name}`, `{path}`), so a
//! failure names its unit. The quality rows of `<step>` judge every `<step>@<unit>` row. Any
//! other layout, and a monorepo with `[repo] one_run_per_step`, keeps one run with every
//! changed unit in `{packages}`.

use crate::config::project::Layout;
use crate::exit::HarnessError;
use crate::verify::packages::expands_units;
use crate::verify::plan::{PlannedStep, Verdict};

use super::{RunInput, expansion};

/// The separator of a per-unit row ID.
const UNIT_SEPARATOR: char = '@';

/// Configured step ID, before the unit was added.
pub(super) fn base(id: &str) -> &str {
    id.split_once(UNIT_SEPARATOR).map_or(id, |(step, _)| step)
}

/// Keep the selected units separate from the configured command until launch.
pub(super) struct Invocation<'a> {
    pub(super) planned: PlannedStep,
    packages: &'a [String],
}

impl Invocation<'_> {
    /// The units that the program gets in `{packages}`.
    pub(super) fn packages(&self) -> &[String] {
        self.packages
    }

    /// The arguments with the unit names and no report path, which differs in each run.
    pub(super) fn expanded(
        &self,
        input: &RunInput<'_>,
        folders: &expansion::Folders<'_>,
        configured: &[String],
    ) -> Vec<String> {
        expansion::expand_for(configured, input.expansion, self.packages, folders)
    }

    /// Insert the report path and unit names after adjusting the Cargo options.
    pub(super) fn arguments(
        &self,
        input: &RunInput<'_>,
        folders: &expansion::Folders<'_>,
        mut configured: Vec<String>,
    ) -> Result<(Vec<String>, Option<String>), HarnessError> {
        let report = super::junit::prepare(&mut configured, input.run_dir, &self.planned.step)?;
        let argv = expansion::expand_for(&configured, input.expansion, self.packages, folders);
        Ok((argv, report))
    }
}

/// Select one invocation per changed unit for a per-unit program.
pub(super) fn split<'a>(input: &'a RunInput<'_>) -> Vec<Invocation<'a>> {
    let project = input.context.project;
    // `[repo] one_run_per_step` (R-332) keeps one run, as in every other layout.
    let monorepo = project.workspace.layout == Layout::Monorepo && !project.repo.one_run_per_step;
    let mut out = Vec::new();
    for planned in input.planned {
        let units = input.expansion.selected(planned.step.packages);
        if !monorepo
            || planned.verdict != Verdict::Run
            || !expands_units(&planned.step)
            || units.is_empty()
        {
            out.push(Invocation {
                planned: planned.clone(),
                packages: units,
            });
            continue;
        }
        let parser = planned.step.parse.parser_of(&planned.step.id);
        for (index, unit) in units.iter().enumerate() {
            let mut copy = planned.clone();
            copy.step.parse.parser = Some(parser.to_owned());
            copy.step.id = format!("{}{UNIT_SEPARATOR}{unit}", planned.step.id);
            // Print GATE-DIFF once, after the last unit.
            copy.gate_diff = planned.gate_diff && index + 1 == units.len();
            out.push(Invocation {
                planned: copy,
                packages: std::slice::from_ref(unit),
            });
        }
    }
    out
}
