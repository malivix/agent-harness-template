//! `harness sync` writes the generated files ([`crate::sync`]). With `--check` it
//! writes nothing, lists each file that differs from what it would write, and exits 1 when one
//! does. Add `--fail-held` to return 1 for held settings too. Use `--pinned` for the
//! workflow PR after a runner upgrade.

use std::path::Path;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::repo;

pub(super) const USAGE: &str = "usage: harness sync [--pinned | --check [--fail-held]]";

/// Runs `sync` in the current checkout.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let mode = match args {
        [] => Mode::Write,
        [flag] if flag == "--pinned" => return write_pinned(&repo::toplevel()?),
        [flag] if flag == "--check" => Mode::Check,
        [flag, held] if flag == "--check" && held == "--fail-held" => {
            return check(&repo::toplevel()?, Check::FilesAndSettings);
        }
        _ => return Err(HarnessError::Usage(USAGE.to_owned())),
    };
    let root = repo::toplevel()?;
    run_in(&root, mode)
}

/// Whether `sync` writes the files or only compares them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Write each file that differs.
    Write,
    /// Write nothing; list each file that differs and exit 1 when one does.
    Check,
}

/// Keep the warning visible even when the caller reads only the last line.
/// Report the key names. Setup commands and other values can be private.
pub(super) fn note_held(lines: &mut Vec<String>, held: &[String]) {
    if held.is_empty() {
        return;
    }
    for key in held {
        lines.push(format!(
            "held: harness/project.toml `{key}` uses the trusted copy"
        ));
    }
    lines.push(
        "Settings held. Check origin/HEAD and the merge base. Update your branch after the settings merge and retry."
            .to_owned(),
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    Files,
    FilesAndSettings,
}

fn check(root: &Path, kind: Check) -> Result<Report, HarnessError> {
    let rendered = crate::sync::render_held(root, None)?;
    let outputs = rendered.outputs;
    let drift = crate::sync::drift(root, &outputs);
    let unsettled = crate::sync::unsettled(root, &outputs)?;
    let mut lines = Vec::new();
    if !drift.is_empty() {
        lines.extend(
            rendered
                .runner_pin
                .as_deref()
                .and_then(super::revision_hint),
        );
    }
    lines.extend(
        drift
            .iter()
            .map(|path| {
                let fix = unsettled.get(path).map_or("harness sync", String::as_str);
                format!("{path}: differs from `harness sync` output; fix: {fix}")
            })
            .chain(crate::sync::key_notes(root)?),
    );
    let code = if drift.is_empty() {
        let status = if rendered.held.is_empty() {
            "up to date"
        } else {
            "match the trusted settings"
        };
        lines.push(format!("sync: {} generated files {status}", outputs.len()));
        if kind == Check::FilesAndSettings && !rendered.held.is_empty() {
            ExitCode::Failed
        } else {
            ExitCode::Success
        }
    } else {
        lines.push(format!(
            "sync: {} of {} generated files differ",
            drift.len(),
            outputs.len()
        ));
        ExitCode::Failed
    };
    note_held(&mut lines, &rendered.held);
    Ok(Report { lines, code })
}

/// Runs `sync` for the project at `root`.
///
/// # Errors
///
/// Returns the config error of a bad project or policy file, or a write error.
pub fn run_in(root: &Path, mode: Mode) -> Result<Report, HarnessError> {
    match mode {
        Mode::Check => check(root, Check::Files),
        Mode::Write => {
            crate::user_settings::check(root)?;
            write(root, crate::sync::render_held(root, None)?)
        }
    }
}

/// Check the exact render that will be written, including its trusted pin.
fn blockers(root: &Path, rendered: &crate::sync::Rendered) -> Result<Vec<String>, HarnessError> {
    let mut lines = Vec::new();
    if !rendered.held.is_empty() {
        note_held(&mut lines, &rendered.held);
        return Ok(lines);
    }
    if let Some(pin) = rendered.runner_pin.as_deref() {
        lines.extend(super::revision_hint(pin));
    } else {
        lines.push("sync: missing or invalid `runner_rev`".to_owned());
        lines.push("help: set `runner_rev` under `[harness]` to a full commit ID".to_owned());
    }
    if lines.is_empty() {
        let kept = crate::sync::unsettled(root, &rendered.outputs)?;
        for path in crate::sync::drift(root, &rendered.outputs) {
            if kept.contains_key(&path) {
                lines.push(format!("sync: local changes in `{path}`"));
                lines.push("help: resolve the changes before retrying".to_owned());
            }
        }
    }
    Ok(lines)
}

fn write_pinned(root: &Path) -> Result<Report, HarnessError> {
    crate::user_settings::check(root)?;
    let rendered = crate::sync::render_held(root, None)?;
    let mut lines = blockers(root, &rendered)?;
    if !lines.is_empty() {
        lines.push("sync: no files written".to_owned());
        return Ok(Report {
            lines,
            code: ExitCode::Failed,
        });
    }
    let written = write(root, rendered)?;
    let mut checked = check(root, Check::FilesAndSettings)?;
    checked.lines.splice(..0, written.lines);
    Ok(checked)
}

fn write(root: &Path, rendered: crate::sync::Rendered) -> Result<Report, HarnessError> {
    let outputs = rendered.outputs;
    let notes = crate::sync::notes(root, &outputs, "sync")?;
    let done = crate::sync::write_recorded(root, &outputs)
        .inspect_err(|_| crate::sync::say_notes(&notes))?;
    let written = &done.written;
    let mut lines: Vec<String> = written.iter().map(|path| format!("wrote {path}")).collect();
    lines.extend(done.kept_lines(root, "sync"));
    lines.extend(notes);
    lines.push(format!(
        "sync: {} of {} generated files written",
        written.len(),
        outputs.len()
    ));
    note_held(&mut lines, &rendered.held);
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}
