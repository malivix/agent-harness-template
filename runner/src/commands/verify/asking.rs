//! The question of a step to its adapter.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use super::{Ran, RunInput, write_log};
use crate::adapters::{ChangedLines, Evidence, OldReports, Request, base_of, can_read};
use crate::checks::measures::when_of;
use crate::checks::{Question, ReadingCell};
use crate::config::gates::{Step, adapter_of};
use crate::engine::answer::Reason;
use crate::engine::facts::{ChangedFile, SourceSet};
use crate::exit::HarnessError;
use crate::measures::{MeasureId, Row, run};
use crate::parsers::facts::Asked;
use crate::sha256;
use crate::verify::plan::{PlannedStep, Verdict};
use crate::verify::render::Ending;

/// The folder of the rooms, below the root.
const ROOMS: &str = ".artifacts/adapters";

/// A question that waits for its answer, and where that is kept.
pub(super) type Pending<'a> = (Asked, &'a ReadingCell);

/// The adapters that the steps of a plan ask.
pub(super) fn adapters(planned: &[PlannedStep]) -> Vec<String> {
    let steps = planned.iter().filter(|own| own.verdict == Verdict::Run);
    let steps = steps.filter(|own| is_question(&own.step));
    let names = steps.filter_map(|own| adapter_of(&own.step.action));
    names.map(|adapter| adapter.name().to_owned()).collect()
}

/// True for a step that asks an adapter.
pub(super) fn is_question(step: &Step) -> bool {
    step.parse.asks_adapter(&step.id)
}

// A build is valid only on a clean checkout of this exact commit.
// Other adapters can answer for the working copy.
fn requested_tree(adapter: &str, set: &SourceSet) -> String {
    if matches!(
        adapter,
        "builds"
            | "named_tests"
            | "counted_copy"
            | "proof_files"
            | "formal"
            | "runtime_checkers"
            | "database_rig"
            | "data_rows"
            | "operations"
            | "browser"
            | "service_rig"
            | "bench"
    ) {
        set.change.head.clone().unwrap_or_default()
    } else {
        tree_of(set)
    }
}

fn build_items(bases: &[crate::config::declared::Declared], row: MeasureId) -> Vec<String> {
    if matches!(
        row.0,
        "undeclared-build-inputs"
            | "setup-idempotence"
            | "destroyed-stateful-parts"
            | "infrastructure-drift"
    ) {
        return crate::measures::input_items(bases, row);
    }
    if row.0 == "builds-per-target" {
        return crate::measures::target_items(bases);
    }
    crate::measures::budgets(bases, row).map_or_else(
        |_reason| Vec::new(),
        |limits| {
            limits
                .into_iter()
                .filter(|(_, l)| l.is_ok())
                .map(|(name, _)| name.to_owned())
                .collect()
        },
    )
}

fn requested_rows(
    project: &crate::checks::ProjectFacts,
    adapter: &str,
    when: crate::measures::RunWhen,
    step: &Step,
) -> Vec<MeasureId> {
    let rows = project.catalog.rows().iter();
    let selected = |id: &str| {
        let declares = |d: &crate::config::declared::Declared| {
            if adapter == "named_tests" {
                d.named_tests.iter().any(|test| test.check.row() == id)
            } else if matches!(id, "cvss" | "epss") {
                d.maintenance_reports.iter().any(|entry| entry.row() == id)
            } else if id == "slsa-level" {
                !d.release_artifacts.is_empty()
            } else if id == "infrastructure-drift" {
                !d.drift.is_empty()
            } else if id == "destroyed-stateful-parts" {
                !d.plans.is_empty()
            } else if id == "setup-idempotence" {
                !d.setups.is_empty()
            } else if id == "undeclared-build-inputs" {
                !d.build_inputs.is_empty()
            } else if id == "builds-per-target" {
                !d.build_targets.is_empty()
            } else if id == "reproducible-build" {
                !d.reproducible.is_empty()
            } else {
                d.limits.iter().any(|l| l.row == id)
            }
        };
        project
            .base_declared
            .as_ref()
            .is_ok_and(|bases| bases.iter().any(declares))
            || project.declared.as_ref().is_ok_and(declares)
    };
    let specific = adapter == "builds"
        && rows
            .clone()
            .any(|row| row.unit.0 == adapter && row.is_built() && selected(row.id.0));
    let is_asked = |row: &&Row| {
        // An optional sample report supplements the separate Python source scan.
        let split = adapter == "data_rows"
            && row.id.0 == "test-data-leakage"
            && step
                .parse
                .reports
                .iter()
                .any(|path| can_read(row.id.0, path));
        (row.unit.0 == adapter || split)
            && (adapter != "proof_files" || row.id.0 == "honest-proof")
            && run::is_due(row, when)
            && (!(adapter == "named_tests"
                || specific
                || matches!(row.id.0, "slsa-level" | "cvss" | "epss"))
                || selected(row.id.0))
            && (!matches!(
                adapter,
                "outside_lists"
                    | "builds"
                    | "named_tests"
                    | "counted_copy"
                    | "formal"
                    | "runtime_checkers"
                    | "database_rig"
                    | "data_rows"
                    | "operations"
                    | "browser"
                    | "service_rig"
                    | "bench"
            ) || row.is_built())
    };
    rows.filter(is_asked).map(|row| row.id).collect()
}

/// Asks the adapter of `step` about all rows of its unit that are due. `None` for a step that
/// asks nothing. Until the answer is read, the rows of the adapter count as failed.
///
/// # Errors
///
/// When the project cannot be read or the question cannot be written.
pub(super) fn ask<'a>(
    input: &RunInput<'a>,
    step: &Step,
    limit: Duration,
) -> Result<Option<Pending<'a>>, HarnessError> {
    let (Some(adapter), true) = (adapter_of(&step.action), is_question(step)) else {
        return Ok(None);
    };
    let adapter = adapter.name();
    let fault = |what: String| HarnessError::Environment {
        what: format!("cannot ask the adapter {adapter}: {what}"),
        install: "repair the cause and run the step again".to_owned(),
    };
    let Some(cell) = input.context.reading else {
        return Err(fault("this run has no engine".to_owned()));
    };
    let when = when_of(input.context);
    let project = cell.project(when).map_err(fault)?;
    let set = cell.sources().map_err(fault)?;
    let rows = requested_rows(project, adapter, when, step);
    let packages = if matches!(adapter, "outside_lists" | "licences") && !rows.is_empty() {
        Some(cell.for_run(when).map_err(fault)?)
    } else {
        None
    };
    let items = |row: &MeasureId| {
        if adapter == "named_tests" {
            let bases = project.base_declared.as_deref().unwrap_or_default();
            return (row.0.to_owned(), crate::measures::named_items(bases, *row));
        }
        if adapter == "builds" {
            let bases = project.base_declared.as_deref().unwrap_or_default();
            let keys = build_items(bases, *row);
            return (row.0.to_owned(), keys);
        }
        if row.0 == "slsa-level" {
            return (row.0.to_owned(), vec!["release".into()]);
        }
        if matches!(row.0, "cvss" | "epss") {
            return (row.0.to_owned(), vec!["publication".into()]);
        }
        if row.0 == "scorecard" {
            return (row.0.to_owned(), vec!["project".into()]);
        }
        if let Some(read) = packages {
            let bases = read.base_formats.as_deref().unwrap_or_default();
            let keys = if adapter == "licences" {
                crate::measures::release_items(&read.formats, &[])
            } else if row.0 == "new-dependency-admission" {
                crate::measures::admission_items(&read.formats, bases)
            } else if matches!(row.0, "version-from-memory" | "look-alike-package") {
                crate::measures::new_items(&read.formats, bases, read.reading.counts.tokens)
            } else {
                crate::measures::release_items(&read.formats, bases)
            };
            return (row.0.to_owned(), keys);
        }
        let own = step.parse.reports.iter();
        let own = own.filter(|path| can_read(row.0, path));
        (
            row.0.to_owned(),
            own.map(|path| format!("report:{path}")).collect(),
        )
    };
    let question = Request {
        format: 1,
        id: String::new(),
        adapter: adapter.to_owned(),
        tree: requested_tree(adapter, set),
        bases: set.change.bases.clone().unwrap_or_default(),
        changed: set.change.files.iter().map(changed_lines).collect(),
        items: rows.iter().map(items).collect::<BTreeMap<_, _>>(),
        rows: rows.iter().map(|row| row.0.to_owned()).collect(),
        probes: Vec::new(),
        seed: 1,
        deadline_s: limit.as_secs().max(1),
        folder: String::new(),
        label: String::new(),
    };
    let old = old_reports(input, step);
    let asked = Asked::open(&input.root.join(ROOMS), question, old)?;
    cell.keep_evidence(Evidence::refused(asked.request(), Reason::ToolFailed));
    Ok(Some((asked, cell)))
}

/// The reports of `step` that nothing in this run vouches for: they were there before it, and the
/// step that wrote them did not have its pass reused. The time of the changed files would not do:
/// a file that is gone has none, and what is new at the merge base is in no list.
fn old_reports(input: &RunInput<'_>, step: &Step) -> OldReports {
    let is_old = |path: &Path| {
        let full = super::step_folder(input, step).join(path);
        let own = full.strip_prefix(input.root).unwrap_or(&full);
        // The adapter says when one is missing.
        input.reports.is_none_or(|reports| reports.is_old(&full))
            && !input.reuse.is_some_and(|reuse| reuse.vouches_for(own))
    };
    let paths = step.parse.reports.iter();
    let old = |base: bool| {
        let paths = paths.clone().filter(|path| {
            let path = Path::new(path);
            if base {
                is_old(&base_of(path))
            } else {
                is_old(path)
            }
        });
        paths.map(|path| format!("report:{path}")).collect()
    };
    OldReports {
        head: old(false),
        base: old(true),
    }
}

/// The step whose question could not be asked fails.
pub(super) fn failed<'a>(log: &Path, error: &HarnessError) -> Result<Ran<'a>, HarnessError> {
    write_log(log, &format!("xtask: {error}\n"))?;
    Ok(Ran::Ended {
        ending: Ending::Fault(error.to_string()),
        program: None,
        key: None,
    })
}

/// What the program of a step reads its question from.
pub(super) fn variables(asked: Option<&Pending<'_>>) -> Vec<(OsString, OsString)> {
    let own = asked.into_iter().flat_map(|(asked, _)| asked.variables());
    own.map(|(name, value)| (name.into(), value)).collect()
}

/// The question for the parser.
pub(super) fn question<'a>(
    input: &RunInput<'_>,
    asked: Option<&'a Pending<'_>>,
) -> Option<Question<'a>> {
    let when = when_of(input.context);
    asked.map(|(asked, cell)| Question { asked, cell, when })
}

/// A name for the files of the head: the commit and what stands at the place of each changed file.
fn tree_of(set: &SourceSet) -> String {
    let mut words = set.change.head.clone().unwrap_or_default();
    for file in &set.change.files {
        for word in [
            "\n",
            &content_of(&set.root.join(&file.path)),
            " ",
            &crate::walk::path_text(&file.path),
        ] {
            words.push_str(word);
        }
    }
    sha256::hex(words.as_bytes())
}

/// A word for what stands at `path`. A link is only what it says: it can lead to a pipe, which never
/// ends, or to a private file outside of the project.
fn content_of(path: &Path) -> String {
    let Ok(meta) = path.symlink_metadata() else {
        return "absent".to_owned();
    };
    if meta.is_symlink() {
        let target = std::fs::read_link(path).unwrap_or_default();
        let target = sha256::hex(target.as_os_str().as_encoded_bytes());
        return format!("link {target}");
    }
    if !meta.is_file() {
        return "no file".to_owned();
    }
    // Not more than it had, also when somebody writes to it at the same time.
    let text = File::open(path).map(|file| file.take(meta.len()));
    let text = text.and_then(|text| sha256::reader_hex(text, &mut Vec::new()));
    text.unwrap_or_else(|_error| "unreadable".to_owned())
}

fn changed_lines(file: &ChangedFile) -> ChangedLines {
    ChangedLines {
        path: crate::walk::path_text(&file.path),
        old_path: file.old_path.as_deref().map(crate::walk::path_text),
        lines: file
            .added
            .iter()
            .map(|range| (range.first, range.last))
            .collect(),
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests;
