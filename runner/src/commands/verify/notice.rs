//! One optional local hint. Never wait for a reader or read a prior run's files.

use std::io::{self, Write};
use std::os::unix::net::UnixDatagram;
use std::path::Path;

use super::{Place, Row, RowKind, RunInput, StepRecord, env_var, step_time};

/// Connect once before running checks. Replacing the receiver path cannot redirect a hint.
pub(super) fn connect(input: &RunInput<'_>) -> Option<UnixDatagram> {
    let vars = input.parent_env;
    let address = Path::new(env_var(vars, "HARNESS_NOTICE_SOCKET")?);
    // Only the fast tier has a deadline. Parallel full runs have multiple segments.
    if !address.is_absolute()
        || input.place != Place::Local
        || input.deadline.is_none()
        || input.report_only
        || !input.report_steps.is_empty()
        || ["CI", "GITHUB_ACTIONS"]
            .iter()
            .any(|key| env_var(vars, key).is_some_and(|v| !v.is_empty()))
    {
        return None;
    }
    let connected = UnixDatagram::unbound().and_then(|socket| {
        socket.set_nonblocking(true)?;
        socket.connect(address)?;
        Ok(socket)
    });
    connected
        .inspect_err(|error| note_loss(input.run_dir, error))
        .ok()
}

/// A later lease can make a path failure belong to another session. Leave those
/// rows to final attribution. Never send a unit name, diagnostic or log path.
pub(super) fn send(
    pending: &mut Option<UnixDatagram>,
    input: &RunInput<'_>,
    record: &StepRecord,
    row: &Row,
    position: usize,
) {
    if !row.kind.fails()
        || (row.kind == RowKind::Fail
            && !record.findings.is_empty()
            && record.findings.iter().all(|finding| finding.path.is_some())
            && crate::ledger::session_of(input.parent_env).is_some())
    {
        return;
    }
    if let Some(socket) = pending.take() {
        let id = step_time::step_label(&row.id, position);
        let message = format!("provisional {} {id}", row.kind.label());
        if let Err(error) = socket.send(message.as_bytes()) {
            note_loss(input.run_dir, &error);
        }
    }
}

/// Count a lost notice without echoing the socket path or writing to a blocked pipe.
fn note_loss(run_dir: &Path, error: &io::Error) {
    if let Ok(mut log) = std::fs::File::create_new(run_dir.join("notice.log")) {
        let _logged = writeln!(log, "1 notice unavailable ({})", error.kind());
    }
}
