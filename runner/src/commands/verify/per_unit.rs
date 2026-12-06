//! Per-unit runs of a monorepo (design D-4).
//!
//! With `[workspace] layout = "monorepo"`, a program step with `scope = "changed-units"` whose
//! arguments hold `{packages}` runs once per changed unit, as the row `<step>@<unit>`. Each run's
//! `{packages}` renders that one unit through `[repo] package_arg` (`{name}`, `{path}`), so a
//! failure names its unit. The quality rows of `<step>` judge every `<step>@<unit>` row. Any
//! other layout keeps one run with every changed unit in `{packages}`.

use crate::config::gates::{Action, Scope};
use crate::config::project::Layout;
use crate::verify::plan::{PlannedStep, Verdict};

use super::{Expansion, RunInput, expand, step_expansion};

/// The separator of a per-unit row ID.
const UNIT_SEPARATOR: char = '@';

/// The planned steps of `input`, each per-unit step split into one step per changed unit.
pub(super) fn split(input: &RunInput<'_>) -> Vec<PlannedStep> {
    if input.context.project.workspace.layout != Layout::Monorepo {
        return input.planned.to_vec();
    }
    let mut out = Vec::new();
    for planned in input.planned {
        let units = step_expansion(input.expansion, planned.step.packages).packages;
        let per_unit = planned.verdict == Verdict::Run
            && planned.step.scope == Scope::ChangedCrates
            && matches!(&planned.step.action, Action::Program { args, .. }
                if args.iter().any(|arg| arg == "{packages}"));
        if !per_unit || units.is_empty() {
            out.push(planned.clone());
            continue;
        }
        let first = out.len();
        for unit in &units {
            out.push(one_unit(planned, input.expansion, unit));
        }
        // Only the last copy keeps the `GATE-DIFF` mark, so the row prints once.
        let last = out.len() - 1;
        for copy in &mut out[first..last] {
            copy.gate_diff = false;
        }
    }
    out
}

/// `planned` for the unit `unit` alone.
fn one_unit(planned: &PlannedStep, expansion: &Expansion, unit: &str) -> PlannedStep {
    let mut copy = planned.clone();
    let parser = planned.step.parse.parser_of(&planned.step.id).to_owned();
    copy.step.parse.parser = Some(parser);
    copy.step.id = format!("{}{UNIT_SEPARATOR}{unit}", planned.step.id);
    if let Action::Program { args, .. } = &mut copy.step.action {
        let alone = Expansion {
            packages: vec![unit.to_owned()],
            lib_packages: vec![unit.to_owned()],
            ..expansion.clone()
        };
        *args = expand(args, &alone);
    }
    copy
}
