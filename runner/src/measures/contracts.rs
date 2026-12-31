//! Offline checks of declared interfaces. Never call a service.
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::SideSet;
use crate::formats::{Contract, ContractKind, Formats};

mod changes;
mod fakes;
mod manifest;
mod messages;
mod style;
#[cfg(test)]
mod tests;

pub(super) const UNIT: Contracts = Contracts;
#[derive(Debug)]
pub(super) struct Contracts;

impl Unit for Contracts {
    fn name(&self) -> UnitName {
        UnitName("contracts")
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            style::RULES
                | style::LEVEL
                | changes::ROW
                | messages::ROW
                | fakes::ROW
                | manifest::DRIFT
                | manifest::SIGNALS
        )
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[changes::ROW], |a| changes::answer(view, a));
        out.answer_due(&[style::RULES], |a| style::conventions(view, a));
        out.answer_due(&[style::LEVEL], |a| style::levels(view, a));
        out.answer_due(&[messages::ROW], |a| {
            view.remaining(|v| messages::answer(v, a))
        });
        out.answer_due(&[fakes::ROW], |a| view.remaining(|v| fakes::answer(v, a)));
        for row in [manifest::DRIFT, manifest::SIGNALS] {
            out.answer_due(&[row], |a| view.remaining(|v| manifest::answer(v, a, row)));
        }
        Ok(())
    }
}

fn documents<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    row: MeasureId,
    input: &'a Formats,
    side: SideSet,
) -> Result<Vec<&'a Contract>, Reason> {
    view.work()
        .draw((view.sources().files.len() + input.gaps.len() + input.contracts.len()) as u64)?;
    let files = view.indexed_files(side);
    let mut skipped = std::collections::HashSet::new();
    let mut report = |gap: Gap| {
        if side == SideSet::HEAD {
            out.unknown(row, gap);
        } else {
            out.unknown_before(row, gap);
        }
    };
    for gap in &input.gaps {
        if files.contains_key(gap.path.as_ref()) {
            skipped.insert(gap.path.as_ref());
            if gap
                .path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("openapi") || s.starts_with("swagger"))
            {
                report(gap.clone());
            }
        }
    }
    let mut result = Vec::new();
    for spec in &input.contracts {
        if spec.kind != ContractKind::OpenApi {
            continue;
        }
        let Some(&(id, file)) = files.get(spec.path.as_ref()) else {
            continue;
        };
        if file.hidden || skipped.contains(spec.path.as_ref()) {
            let reason = if file.hidden {
                Reason::HiddenByGit
            } else {
                Reason::UnknownForm
            };
            if side == SideSet::HEAD {
                out.unknown(row, Gap::file(&spec.path, reason));
            } else {
                out.unknown_before(row, Gap::file(&spec.path, reason));
            }
            continue;
        }
        out.inspected(row, side, id);
        result.push(spec);
    }
    Ok(result)
}

fn moves<'a>(
    view: &View<'a>,
) -> Result<std::collections::BTreeMap<&'a std::path::Path, &'a std::path::Path>, Reason> {
    let change = view.change()?;
    view.work().draw(change.files.len() as u64)?;
    Ok(change
        .files
        .iter()
        .filter_map(|file| Some((file.path.as_ref(), file.old_path.as_deref()?)))
        .collect())
}
