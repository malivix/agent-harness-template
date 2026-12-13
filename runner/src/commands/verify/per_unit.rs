//! Per-unit runs of a monorepo (design D-4).
//!
//! With `[workspace] layout = "monorepo"`, a program step with `scope = "changed-units"` whose
//! arguments hold `{packages}` runs once per changed unit, as the row `<step>@<unit>`. Each run's
//! `{packages}` renders that one unit through `[repo] package_arg` (`{name}`, `{path}`), so a
//! failure names its unit. The quality rows of `<step>` judge every `<step>@<unit>` row. Any
//! other layout keeps one run with every changed unit in `{packages}`.

use crate::config::gates::Action;
use crate::config::project::Layout;
use crate::verify::packages::expands_units;
use crate::verify::plan::{PlannedStep, Verdict};

use super::{RunInput, expansion::expand_for};

/// The separator of a per-unit row ID.
const UNIT_SEPARATOR: char = '@';

/// The planned steps of `input`, each per-unit step split into one step per changed unit.
pub(super) fn split(input: &RunInput<'_>) -> Vec<PlannedStep> {
    let monorepo = input.context.project.workspace.layout == Layout::Monorepo;
    let folders = input.expansion.folders();
    let mut out = Vec::new();
    for planned in input.planned {
        if planned.verdict != Verdict::Run {
            out.push(planned.clone());
            continue;
        }
        let units = input.expansion.selected(planned.step.packages);
        let prepare = |selected: &[String]| {
            let mut copy = planned.clone();
            if let Action::Program { args, .. } = &mut copy.step.action {
                *args = expand_for(args, input.expansion, selected, &folders);
            }
            copy
        };
        if !monorepo || !expands_units(&planned.step) || units.is_empty() {
            out.push(prepare(units));
            continue;
        }
        let parser = planned.step.parse.parser_of(&planned.step.id);
        for (index, unit) in units.iter().enumerate() {
            let mut copy = prepare(std::slice::from_ref(unit));
            copy.step.parse.parser = Some(parser.to_owned());
            copy.step.id = format!("{}{UNIT_SEPARATOR}{unit}", planned.step.id);
            // Print GATE-DIFF once, after the last unit.
            copy.gate_diff = planned.gate_diff && index + 1 == units.len();
            out.push(copy);
        }
    }
    out
}
