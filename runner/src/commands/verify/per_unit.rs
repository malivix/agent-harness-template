//! Per-unit runs of a monorepo (design D-4).
//!
//! With `[workspace] layout = "monorepo"`, a program step with `scope = "changed-units"` whose
//! arguments hold `{packages}` runs once per changed unit, as the row `<step>@<unit>`. Each run's
//! `{packages}` renders that one unit through `[repo] package_arg` (`{name}`, `{path}`), so a
//! failure names its unit. The quality rows of `<step>` judge every `<step>@<unit>` row. Any
//! other layout keeps one run with every changed unit in `{packages}`.

use crate::config::project::Layout;
use crate::exit::HarnessError;
use crate::verify::packages::expands_units;
use crate::verify::plan::{PlannedStep, Verdict};

use super::{RunInput, expansion, locked};

/// The separator of a per-unit row ID.
const UNIT_SEPARATOR: char = '@';

/// Keep the selected units separate from the configured command until launch.
pub(super) struct Invocation<'a> {
    pub(super) planned: PlannedStep,
    packages: &'a [String],
}

impl Invocation<'_> {
    /// Apply Cargo options before inserting literal package names and paths.
    pub(super) fn arguments(
        &self,
        input: &RunInput<'_>,
        folders: &expansion::Folders<'_>,
        program: &str,
        args: &[String],
    ) -> Result<(Vec<String>, Option<String>), HarnessError> {
        let mut configured = locked(
            (input.root, self.planned.step.dir.as_deref()),
            input.context.merge_base,
            program,
            args.to_vec(),
        )?;
        let report = super::junit::prepare(&mut configured, input.run_dir, &self.planned.step.id)?;
        let argv = expansion::expand_for(&configured, input.expansion, self.packages, folders);
        Ok((argv, report))
    }
}

/// Select one invocation per changed unit for a per-unit program.
pub(super) fn split<'a>(input: &'a RunInput<'_>) -> Vec<Invocation<'a>> {
    let monorepo = input.context.project.workspace.layout == Layout::Monorepo;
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
