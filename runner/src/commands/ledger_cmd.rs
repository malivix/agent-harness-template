//! `harness ledger verify|add|list`: the ledger of design D-7 item 1 (see [`crate::ledger`]).
//!
//! - `verify` checks the hash chain of every kind file and the tail anchor; a break, a
//!   truncation or a missing kind file exits 1.
//! - `add [--kind note] --check <id> --class <class> [--rule <ID>]... --summary "<text>"`
//!   appends one `note` record: an agent's own note. Only the runner writes the other kinds
//!   (`verify`, `run`, `hook`, `blocked`, `owner`), so an agent cannot forge the evidence
//!   `improve` reads (finding S10).
//! - `list [--kind <kind>]` prints one line per record.

use std::ffi::OsString;
use std::path::PathBuf;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::ledger::{self, Class, Entry};

pub(super) const USAGE: &str = "usage: harness ledger verify | list [--kind <kind>] | add [--kind note] \
                     --check <id> --class <class> [--rule <ID>]... --summary \"<text>\"";

fn usage(text: &str) -> HarnessError {
    HarnessError::Usage(format!("{text}\n{USAGE}"))
}

/// The ledger root of the current folder: the workspace root at a workspace, else the ledger
/// root of the checkout.
///
/// # Errors
///
/// Returns the error of [`crate::repo::toplevel`].
pub fn here() -> Result<PathBuf, HarnessError> {
    if let Some(root) = std::env::current_dir()
        .ok()
        .and_then(|folder| crate::workspace::root_of(&folder))
    {
        return Ok(root);
    }
    Ok(ledger::root_for(&crate::repo::toplevel()?))
}

/// Runs the command.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let root = here()?;
    match args.split_first() {
        Some((verb, [])) if verb == "verify" => Ok(verify(&root)),
        Some((verb, rest)) if verb == "list" => list(&root, rest),
        Some((verb, rest)) if verb == "add" => {
            let vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
            let entry = parse_add(rest, &vars, crate::clock::now())?;
            let mut entry = entry;
            entry.repo = ledger::repo_name(&root);
            ledger::append(&root, &entry)?;
            Ok(Report {
                lines: vec![format!(
                    "ledger: recorded {} {}",
                    entry.kind,
                    entry.class.name()
                )],
                code: ExitCode::Success,
            })
        }
        _ => Err(usage("unknown ledger command")),
    }
}

fn verify(root: &std::path::Path) -> Report {
    let (faults, checked) = ledger::verify_chain(root);
    let mut lines = faults.clone();
    let code = if faults.is_empty() {
        lines.push(format!("ledger: chain holds; {checked} records checked"));
        ExitCode::Success
    } else {
        lines.push(format!(
            "ledger: chain broken; {} faults in {checked} records",
            faults.len()
        ));
        ExitCode::Failed
    };
    Report { lines, code }
}

fn list(root: &std::path::Path, args: &[String]) -> Result<Report, HarnessError> {
    let kind = match args {
        [] => None,
        [flag, kind] if flag == "--kind" => Some(kind.as_str()),
        _ => return Err(usage("bad list flags")),
    };
    let lines = ledger::read_all(root)
        .into_iter()
        .filter(|line| kind.is_none_or(|kind| line.kind == kind))
        .map(|line| {
            let entry = line.entry;
            format!(
                "{}:{} {} {} {} {} [{}] {}",
                line.kind,
                line.number,
                entry.ts,
                entry.repo,
                entry.check,
                entry.class.name(),
                entry.rules.join(","),
                entry.summary
            )
        })
        .collect();
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}

/// Parses the flags of `add` into a record stamped `now`, with the session from `vars`.
fn parse_add(
    args: &[String],
    vars: &[(OsString, OsString)],
    now: u64,
) -> Result<Entry, HarnessError> {
    let mut kind = None;
    let mut check = None;
    let mut class = None;
    let mut rules = Vec::new();
    let mut summary = None;
    let mut words = args.iter();
    while let Some(flag) = words.next() {
        let value = words
            .next()
            .ok_or_else(|| usage(&format!("`{flag}` needs a value")))?
            .clone();
        match flag.as_str() {
            "--kind" => kind = Some(value),
            "--check" => check = Some(value),
            "--class" => {
                class = Some(
                    Class::parse(&value)
                        .ok_or_else(|| usage(&format!("`{value}` is no ledger class")))?,
                );
            }
            "--rule" => rules.push(value),
            "--summary" => summary = Some(value),
            other => return Err(usage(&format!("unknown flag `{other}`"))),
        }
    }
    let kind = kind.unwrap_or_else(|| ledger::NOTE.to_owned());
    if kind != ledger::NOTE {
        return Err(usage(&format!(
            "`add` writes only `{}` records; the runner alone writes `{kind}` records",
            ledger::NOTE
        )));
    }
    let (Some(check), Some(class), Some(summary)) = (check, class, summary) else {
        return Err(usage("`add` needs --check, --class and --summary"));
    };
    let mut entry = Entry::new(&kind, &check, class, now);
    entry.rules = rules;
    entry.summary = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    entry.session = ledger::session_of(vars);
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn add_parses_a_note() {
        let vars = vec![(OsString::from("HARNESS_SESSION"), OsString::from("s1"))];
        let entry = parse_add(
            &words(&[
                "--check",
                "deny-git-push-force",
                "--class",
                "policy-deny",
                "--rule",
                "AGT-07",
                "--summary",
                "git push --force\nwas denied",
            ]),
            &vars,
            1_795_000_000,
        )
        .unwrap();
        assert_eq!(entry.kind, "note");
        assert_eq!(entry.class, Class::PolicyDeny);
        assert_eq!(entry.rules, ["AGT-07"]);
        assert_eq!(entry.summary, "git push --force was denied");
        assert_eq!(entry.session.as_deref(), Some("s1"));
    }

    /// Finding S10: an agent cannot append a record of a kind the runner writes.
    #[test]
    fn add_refuses_every_kind_but_note() {
        for kind in ["hook", "verify", "run", "blocked", "owner"] {
            let error = parse_add(
                &words(&[
                    "--kind",
                    kind,
                    "--check",
                    "x",
                    "--class",
                    "lint",
                    "--summary",
                    "y",
                ]),
                &[],
                0,
            )
            .unwrap_err()
            .to_string();
            assert!(error.contains("writes only `note` records"), "{error}");
        }
        parse_add(
            &words(&[
                "--kind",
                "note",
                "--check",
                "x",
                "--class",
                "lint",
                "--summary",
                "y",
            ]),
            &[],
            0,
        )
        .unwrap();
    }

    #[test]
    fn add_refuses_missing_and_unknown_values() {
        parse_add(&words(&["--kind", "note"]), &[], 0).unwrap_err();
        parse_add(
            &words(&[
                "--kind",
                "note",
                "--check",
                "x",
                "--class",
                "bad",
                "--summary",
                "y",
            ]),
            &[],
            0,
        )
        .unwrap_err();
        parse_add(&words(&["--kind"]), &[], 0).unwrap_err();
    }

    #[test]
    fn verify_reports_a_broken_chain() {
        let fixture = crate::fixture::Fixture::new("ledger_cmd_verify");
        let mut entry = Entry::new("hook", "x", Class::PolicyDeny, 0);
        entry.summary = "denied".to_owned();
        ledger::append(fixture.root(), &entry).unwrap();
        ledger::append(fixture.root(), &entry).unwrap();
        assert_eq!(verify(fixture.root()).code, ExitCode::Success);
        let path = fixture.root().join(".harness/ledger/hook.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replacen("denied", "DENIED", 1)).unwrap();
        let report = verify(fixture.root());
        assert_eq!(report.code, ExitCode::Failed);
        assert!(
            report
                .lines
                .last()
                .unwrap()
                .contains("chain broken; 1 faults in 2")
        );
    }
}
