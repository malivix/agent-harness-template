//! `harness lease take|release|list`: path leases between agent sessions (see [`crate::lease`]).
//!
//! - `take <paths...> [--ttl 2h] [--session <id>]` exits 1 and names the holder when another
//!   session holds an overlapping lease.
//! - `release [<paths...>] [--session <id>]` frees the named paths, or every lease of the
//!   session.
//! - `list` prints every live lease.
//!
//! The session is `--session`, else the first of [`crate::ledger::SESSION_VARS`] that is set.
//! Paths are relative to the lease root; at a workspace root that is the root itself.

use std::ffi::OsString;
use std::path::PathBuf;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::lease::{self, Taken};

pub(super) const USAGE: &str = "usage: harness lease take <paths...> [--ttl <n>s|m|h] [--session <id>] | \
                     release [<paths...>] [--session <id>] | list";

fn usage(text: &str) -> HarnessError {
    HarnessError::Usage(format!("{text}\n{USAGE}"))
}

/// The parsed flags and paths.
#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    paths: Vec<String>,
    ttl_s: Option<u64>,
    session: Option<String>,
}

/// `2h`, `30m`, `90s` or a bare number of seconds.
fn ttl(text: &str) -> Option<u64> {
    let (number, unit) = match text.char_indices().last()? {
        (at, 'h') => (&text[..at], 3600),
        (at, 'm') => (&text[..at], 60),
        (at, 's') => (&text[..at], 1),
        _ => (text, 1),
    };
    number
        .parse::<u64>()
        .ok()
        .filter(|value| *value > 0)
        .map(|value| value.saturating_mul(unit))
}

fn parse(args: &[String]) -> Result<Args, HarnessError> {
    let mut parsed = Args::default();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--ttl" => {
                let value = words.next().ok_or_else(|| usage("`--ttl` needs a value"))?;
                parsed.ttl_s =
                    Some(ttl(value).ok_or_else(|| usage(&format!("bad ttl `{value}`")))?);
            }
            "--session" => {
                let value = words.next().filter(|value| !value.starts_with('-'));
                parsed.session = Some(
                    value
                        .ok_or_else(|| usage("`--session` needs an id"))?
                        .clone(),
                );
            }
            flag if flag.starts_with('-') => return Err(usage(&format!("unknown flag `{flag}`"))),
            path => parsed.paths.push(path.to_owned()),
        }
    }
    Ok(parsed)
}

fn lease_root() -> Result<PathBuf, HarnessError> {
    if let Some(root) = std::env::current_dir()
        .ok()
        .and_then(|here| crate::workspace::root_of(&here))
    {
        return Ok(root);
    }
    Ok(lease::root_and_prefix(&crate::repo::toplevel()?).0)
}

/// Runs the command.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let root = lease_root()?;
    let now = crate::clock::now();
    let vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    let Some((verb, rest)) = args.split_first() else {
        return Err(usage("missing command"));
    };
    let parsed = parse(rest)?;
    let session = || {
        parsed
            .session
            .clone()
            .or_else(|| crate::ledger::session_of(&vars))
            .ok_or_else(|| usage("no session: pass --session <id> or set HARNESS_SESSION"))
    };
    match verb.as_str() {
        "take" if !parsed.paths.is_empty() => {
            let ttl_s = parsed.ttl_s.unwrap_or(lease::DEFAULT_TTL_S);
            let session = session()?;
            Ok(
                match lease::take(&root, &session, &parsed.paths, (now, ttl_s))? {
                    Taken::Granted => Report {
                        lines: vec![format!(
                            "lease: {session} holds {} for {ttl_s} s",
                            parsed.paths.join(", ")
                        )],
                        code: ExitCode::Success,
                    },
                    Taken::Refused(clashes) => Report {
                        lines: clashes
                            .iter()
                            .map(|lease| {
                                format!(
                                    "lease: {} is held by {} until {}",
                                    lease.path,
                                    lease.session,
                                    crate::clock::utc_time(lease.expires)
                                )
                            })
                            .collect(),
                        code: ExitCode::Failed,
                    },
                },
            )
        }
        "release" => {
            let session = session()?;
            let count = lease::release(&root, &session, &parsed.paths, now)?;
            Ok(Report {
                lines: vec![format!("lease: released {count} of {session}")],
                code: ExitCode::Success,
            })
        }
        "list" if parsed.paths.is_empty() => {
            let mut lines: Vec<String> = lease::live(&root, now)
                .iter()
                .map(|lease| {
                    format!(
                        "{} {} until {}",
                        lease.session,
                        lease.path,
                        crate::clock::utc_time(lease.expires)
                    )
                })
                .collect();
            lines.push(format!("lease: {} live", lines.len()));
            Ok(Report {
                lines,
                code: ExitCode::Success,
            })
        }
        _ => Err(usage("unknown lease command")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ttl_reads_units() {
        assert_eq!(ttl("2h"), Some(7200));
        assert_eq!(ttl("30m"), Some(1800));
        assert_eq!(ttl("45s"), Some(45));
        assert_eq!(ttl("90"), Some(90));
        assert_eq!(ttl("0h"), None);
        assert_eq!(ttl("h"), None);
        assert_eq!(ttl("2d"), None);
    }

    #[test]
    fn parse_splits_paths_and_flags() {
        let words: Vec<String> = ["src/a", "--ttl", "1h", "--session", "s9", "docs"]
            .iter()
            .map(|word| (*word).to_owned())
            .collect();
        let parsed = parse(&words).unwrap();
        assert_eq!(parsed.paths, ["src/a", "docs"]);
        assert_eq!(parsed.ttl_s, Some(3600));
        assert_eq!(parsed.session.as_deref(), Some("s9"));
        parse(&["--force".to_owned()]).unwrap_err();
    }
}
