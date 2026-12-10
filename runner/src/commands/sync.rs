//! `harness sync [--check]`: writes the generated files ([`crate::sync`]). With `--check` it
//! writes nothing, lists each file that differs from what it would write, and exits 1 when one
//! does.

use std::path::Path;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::repo;

const USAGE: &str = "usage: harness sync [--check]";

/// Runs `sync` in the current checkout.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let mode = match args {
        [] => Mode::Write,
        [flag] if flag == "--check" => Mode::Check,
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

/// One line per trust-bearing key the head copy changed: the render used the trusted value
/// (ruling R-80).
fn held_lines(held: &[String]) -> Vec<String> {
    held.iter()
        .map(|key| {
            format!(
                "held: harness/project.toml `{key}` renders from the merge base's copy; it \
                 takes effect once the change is merged and `harness sync` runs again"
            )
        })
        .collect()
}

/// Runs `sync` for the project at `root`.
///
/// # Errors
///
/// Returns the config error of a bad project or policy file, or a write error.
pub fn run_in(root: &Path, mode: Mode) -> Result<Report, HarnessError> {
    let rendered = crate::sync::render_held(root, None)?;
    let outputs = rendered.outputs;
    let held = held_lines(&rendered.held);
    if mode == Mode::Check {
        let drift = crate::sync::drift(root, &outputs);
        let unsettled = crate::sync::unsettled(root, &outputs)?;
        let mut lines: Vec<String> = drift
            .iter()
            .map(|path| {
                let fix = unsettled.get(path).map_or("harness sync", String::as_str);
                format!("{path}: differs from `harness sync` output; fix: {fix}")
            })
            .chain(held)
            .chain(crate::sync::key_notes(root)?)
            .collect();
        let code = if drift.is_empty() {
            lines.push(format!(
                "sync: {} generated files up to date",
                outputs.len()
            ));
            ExitCode::Success
        } else {
            lines.push(format!(
                "sync: {} of {} generated files differ",
                drift.len(),
                outputs.len()
            ));
            ExitCode::Failed
        };
        return Ok(Report { lines, code });
    }
    let notes = crate::sync::notes(root, &outputs, "sync")?;
    let done = crate::sync::write_recorded(root, &outputs)?;
    let written = &done.written;
    let mut lines: Vec<String> = written.iter().map(|path| format!("wrote {path}")).collect();
    lines.extend(done.kept_lines(root, "sync"));
    lines.extend(notes);
    lines.extend(held);
    lines.push(format!(
        "sync: {} of {} generated files written",
        written.len(),
        outputs.len()
    ));
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}
