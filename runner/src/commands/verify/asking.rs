//! The question of a step to its adapter.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
    let catalog = &cell.project(when).map_err(fault)?.catalog;
    let set = cell.sources().map_err(fault)?;
    let rows = catalog.rows().iter();
    let is_asked = |row: &&Row| row.unit.0 == adapter && run::is_due(row, when);
    let rows: Vec<MeasureId> = rows.filter(is_asked).map(|row| row.id).collect();
    let items = |row: &MeasureId| {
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
        tree: tree_of(set),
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
    let started = SystemTime::now().checked_sub(input.started.elapsed());
    let is_old = |path: &Path| {
        let full = super::step_folder(input, step).join(path);
        let Ok(written) = full.symlink_metadata().and_then(|meta| meta.modified()) else {
            // The adapter says that it is missing.
            return false;
        };
        let is_new = started.is_some_and(|started| is_since(written, started));
        let own = full.strip_prefix(input.root).unwrap_or(&full);
        !is_new && !input.reuse.is_some_and(|reuse| reuse.vouches_for(own))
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

/// Whether a file was `written` after `started`. The clock of a file system can lag behind by one
/// tick, and some keep whole seconds.
fn is_since(written: SystemTime, started: SystemTime) -> bool {
    const TICK: Duration = Duration::from_millis(10);
    let since = |time: SystemTime| time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (written, started) = (since(written), since(started).saturating_sub(TICK));
    if written.subsec_nanos() == 0 {
        written.as_secs() >= started.as_secs()
    } else {
        written >= started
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
