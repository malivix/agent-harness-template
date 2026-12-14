//! `harness sync [--check [--fail-held]]`: writes the generated files ([`crate::sync`]). With `--check` it
//! writes nothing, lists each file that differs from what it would write, and exits 1 when one
//! does. Add `--fail-held` to return 1 for held settings too.

use std::path::Path;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::repo;

const USAGE: &str = "usage: harness sync [--check [--fail-held]]";

/// Runs `sync` in the current checkout.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let mode = match args {
        [] => Mode::Write,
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
        "Settings held. Check origin/HEAD and the merge base. Run `harness sync` after the settings merge."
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
    if mode == Mode::Check {
        return check(root, Check::Files);
    }
    let rendered = crate::sync::render_held(root, None)?;
    let outputs = rendered.outputs;
    let notes = crate::sync::notes(root, &outputs, "sync")?;
    let done = crate::sync::write_recorded(root, &outputs)?;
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
