//! The same bounded version command for verification and setup.

use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::config::gates::{FAST_DEADLINE_S, GatesFile};
use crate::config::tools::{self, Installed};
use crate::exit::HarnessError;
use crate::verify::plan::{Place, Tier};
use crate::verify::run_step::{Deadline, Listing, capture_output};

/// Setup has no tier clock. Use the existing fast limit for unassigned tools
/// and diagnostics. Preserve terminal signals in interactive sessions. For
/// unattended setup, use the same group cleanup as CI verification.
pub(super) fn setup_deadline(seconds: Option<u32>) -> Deadline {
    let terminal = io::stdin().is_terminal();
    Deadline {
        start: Instant::now(),
        limit: Duration::from_secs(u64::from(seconds.unwrap_or(FAST_DEADLINE_S))),
        place: if terminal { Place::Local } else { Place::Ci },
    }
}

/// Use the first step that names the key in the selected tier or in tier order.
pub(super) fn tool_deadline(
    tool: &tools::Tool,
    gates: Option<&GatesFile>,
    tier: Option<Tier>,
) -> Deadline {
    let seconds = gates.and_then(|file| {
        [Tier::Fast, Tier::Full, Tier::Scheduled]
            .into_iter()
            .filter(|candidate| tier.is_none_or(|selected| selected == *candidate))
            .flat_map(|candidate| candidate.steps(file))
            .filter(|step| step.tool.as_deref() == Some(&tool.key))
            .find_map(|step| step.timeout_s)
    });
    setup_deadline(seconds)
}

/// Capture can finish within the limit while parsing ends too late.
fn read_digest(stdout: &[u8], deadline: Option<Deadline>) -> io::Result<String> {
    checked_digest(
        crate::hash::digest_in(&String::from_utf8_lossy(stdout)),
        deadline,
    )
}

fn checked_digest(digest: Option<String>, deadline: Option<Deadline>) -> io::Result<String> {
    if deadline.is_some_and(|limit| limit.start.elapsed() >= limit.limit) {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "hash parsing timed out",
        ));
    }
    digest.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing SHA-256"))
}

const OPENSSL: &str = "/usr/bin/openssl";

/// Only use the system copy when the caller includes its directory in PATH.
/// Other workers keep the existing platform command.
fn can_use_system_digest(path: &Path) -> bool {
    cfg!(any(target_os = "linux", target_os = "macos"))
        && path.is_absolute()
        && std::env::var_os("PATH").is_some_and(|search| {
            std::env::split_paths(&search).any(|folder| folder == Path::new("/usr/bin"))
        })
        && Path::new(OPENSSL).is_file()
}

/// A binary SHA-256 response must contain exactly 32 bytes, with no text or filename.
fn read_binary_digest(stdout: &[u8], deadline: Option<Deadline>) -> io::Result<String> {
    use std::fmt::Write as _;
    let mut digest = String::with_capacity(64);
    if stdout.len() != 32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid SHA-256 size",
        ));
    }
    for byte in stdout {
        write!(digest, "{byte:02x}").map_err(io::Error::other)?;
    }
    checked_digest(Some(digest), deadline)
}

type DigestReader = fn(&[u8], Option<Deadline>) -> io::Result<String>;

/// Keep the output format with the command that selects it.
fn digest_command(path: &Path) -> (Command, DigestReader) {
    if can_use_system_digest(path) {
        let mut command = Command::new(OPENSSL);
        command
            .env_clear()
            .args(["dgst", "-sha256", "-binary"])
            .arg(path);
        (command, read_binary_digest)
    } else {
        let (program, arguments) = crate::hash::hash_command(path);
        let mut command = Command::new(program);
        command.args(arguments).env_remove("GH_TOKEN");
        (command, read_digest)
    }
}

/// Hash the file under the same deadline as the version command.
pub(super) fn digest_before(
    path: &Path,
    deadline: Option<Deadline>,
) -> Result<String, HarnessError> {
    let (mut command, parse) = digest_command(path);
    let program = command.get_program().to_string_lossy().into_owned();
    let failed = |cause: String| HarnessError::Environment {
        what: format!("cannot hash `{}` with `{program}`: {cause}", path.display()),
        install: format!("check `{program}`, file access and the time limit"),
    };
    match capture_output(&mut command, deadline) {
        Err(error) | Ok(Listing::StartError(error)) => Err(failed(error.to_string())),
        Ok(Listing::Output(output)) if output.status == Some(0) => {
            parse(&output.stdout, deadline).map_err(|error| failed(error.to_string()))
        }
        Ok(Listing::Output(output)) => Err(failed(output.status.map_or_else(
            || "process stopped without a status".to_owned(),
            |status| format!("exit status `{status}`"),
        ))),
    }
}

pub(super) fn installed(
    root: &Path,
    tool: &tools::Tool,
    gates: Option<&GatesFile>,
    tier: Option<Tier>,
) -> Result<Installed, HarnessError> {
    let deadline = Some(tool_deadline(tool, gates, tier));
    let path = tools::binary_path(root, &tool.key);
    pinned_before(&path, tool, deadline, || {
        "cargo xtask tools install".to_owned()
    })
}

pub(super) fn pinned_before(
    path: &Path,
    tool: &tools::Tool,
    deadline: Option<Deadline>,
    recovery: impl Fn() -> String,
) -> Result<Installed, HarnessError> {
    let found = tool.checked_probe(
        path,
        |file| digest_before(file, deadline),
        || probe_before(path, tool, deadline),
        recovery,
    )?;
    if let Some(limit) = deadline {
        limit.check()?;
    }
    Ok(found)
}

/// Check the deadline again after parsing, even for an absent tool.
pub(super) fn probe_before(
    path: &Path,
    tool: &tools::Tool,
    deadline: Option<Deadline>,
) -> Result<Installed, HarnessError> {
    let result = tools::probe_with(path, tool, |command| {
        match capture_output(command, deadline)? {
            Listing::StartError(error) => Err(error),
            Listing::Output(output) => tools::reported_version(
                output.status,
                &output.stdout,
                &output.stderr,
                deadline.map(|d| d.start + d.limit),
            ),
        }
    })?;
    if let Some(limit) = deadline {
        limit.check()?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_digest_checks_size_bytes_and_deadline() {
        for size in [0, 31, 33, 64] {
            let error = read_binary_digest(&vec![0; size], None).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
        let bytes = [0, 10, 128, 255].repeat(8);
        assert_eq!(
            read_binary_digest(&bytes, None).unwrap(),
            "000a80ff".repeat(8)
        );
        let expired = Deadline {
            start: Instant::now(),
            limit: Duration::ZERO,
            place: Place::Local,
        };
        let late = read_binary_digest(&bytes, Some(expired)).unwrap_err();
        assert_eq!(late.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn expired_digest_cannot_confirm_a_cached_install() {
        let bytes = "a".repeat(64);
        let expired = Deadline {
            start: Instant::now(),
            limit: Duration::ZERO,
            place: Place::Local,
        };
        let late = read_digest(bytes.as_bytes(), Some(expired)).unwrap_err();
        assert_eq!(late.kind(), io::ErrorKind::TimedOut);
        assert_eq!(read_digest(bytes.as_bytes(), None).unwrap(), bytes);
    }
}
