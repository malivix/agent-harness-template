//! `harness improve [--max N] [--since YYYY-MM-DD] [--force]`: the report-first improvement
//! loop of design D-7 (docs/improve.md).
//!
//! It reads the ledger, applies the promotion ladder ([`ladder`]) and writes at most N (default
//! 3) proposal files `docs/harness/proposals/<date>-<slug>.md`. Each proposal changes one item
//! by rule ID and carries its ledger evidence, a falsifiable prediction with a check date, the
//! adoption-door checklist and its tier. A slug that already has a proposal file is not written
//! again.
//!
//! One harness change in flight: while `docs/harness/in-flight.md` names an open entry
//! ([`crate::checks::in_flight`]), the command writes nothing. `--force` overrides that only for
//! a person: stdin is a TTY and no agent variable is set ([`crate::agent::session`]; finding
//! S11). The `in-flight` check holds the same limit against the merge base
//! for every branch.
//!
//! The command never edits a gate, a rule or a standard itself. It only writes proposals.

mod ladder;
mod proposal;

use std::path::{Path, PathBuf};

use super::Report;
use crate::exit::{ExitCode, HarnessError};

/// The proposals folder, relative to the root.
pub(super) const PROPOSALS: &str = "docs/harness/proposals";

/// The in-flight file, relative to the root.
pub(super) const IN_FLIGHT: &str = crate::checks::in_flight::FILE;

/// The default most proposals one run writes.
const DEFAULT_MAX: usize = 3;

pub(super) const USAGE: &str =
    "usage: harness improve [--max <n>] [--since <YYYY-MM-DD>] [--force]";

fn usage(text: &str) -> HarnessError {
    HarnessError::Usage(format!("{text}\n{USAGE}"))
}

/// The parsed command line.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    max: usize,
    since: Option<String>,
    force: bool,
}

fn parse(args: &[String]) -> Result<Options, HarnessError> {
    let mut options = Options {
        max: DEFAULT_MAX,
        since: None,
        force: false,
    };
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--max" => {
                let value = words
                    .next()
                    .ok_or_else(|| usage("`--max` needs a number"))?;
                options.max = value
                    .parse()
                    .map_err(|_error| usage(&format!("`{value}` is not a number")))?;
            }
            "--since" => {
                let value = words
                    .next()
                    .ok_or_else(|| usage("`--since` needs a date"))?;
                if !is_date(value) {
                    return Err(usage(&format!("`{value}` is not a YYYY-MM-DD date")));
                }
                options.since = Some(value.clone());
            }
            "--force" => options.force = true,
            other => return Err(usage(&format!("unknown argument `{other}`"))),
        }
    }
    Ok(options)
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, byte)| {
            if at == 4 || at == 7 {
                *byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
}

/// Runs the command at the current root, with the real clock and terminal.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    use std::io::IsTerminal as _;
    let options = parse(args)?;
    let root = super::ledger_cmd::here()?;
    let person =
        std::io::stdin().is_terminal() && !crate::agent::session(&crate::agent::process_vars());
    run_in(&root, &options, (crate::clock::now(), person))
}

/// Whether `docs/harness/in-flight.md` names an open harness change, and a warning when only
/// the working tree could be read (review finding 12). In a git checkout the merge base's copy
/// with the trusted default branch ([`crate::git::trusted_default_branch`]) holds a branch too,
/// so closing the entry on the branch does not lift it. With no git the working tree is read and
/// the warning says so. **Proposed** (R-66).
fn in_flight(root: &Path) -> (bool, Option<String>) {
    let here = crate::checks::in_flight::has_open(root);
    if !root.join(".git").exists() {
        let warning = root.join(IN_FLIGHT).is_file().then(|| {
            format!(
                "improve: warning: no git, so {IN_FLIGHT} was read from the working tree, which \
                 an agent can edit"
            )
        });
        return (here, warning);
    }
    let branch = crate::git::trusted_default_branch(root);
    let base = crate::git::merge_base(root, &branch).ok().flatten();
    let based = base
        .and_then(|base| crate::git::show(root, &base, IN_FLIGHT).ok().flatten())
        .is_some_and(|text| {
            crate::checks::in_flight::entries(&text)
                .iter()
                .any(|entry| entry.open)
        });
    (here || based, None)
}

/// The report of a run that an open harness change holds.
fn held(options: &Options, warning: Option<String>) -> Report {
    let why = if options.force {
        "--force needs a person at a terminal with no agent session variables; an agent run \
         cannot force it"
    } else {
        "close it first, or a person may pass --force"
    };
    let mut lines = vec![format!(
        "improve: {IN_FLIGHT} names an open harness change; one change in flight at a time \
         (design D-7): {why}"
    )];
    lines.extend(warning);
    Report {
        lines,
        code: ExitCode::Failed,
    }
}

/// True when a proposal file for `slug` exists, under any date.
fn has_proposal(folder: &Path, slug: &str) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.get(11..)
                .is_some_and(|rest| rest == format!("{slug}.md"))
        })
    })
}

fn run_in(
    root: &Path,
    options: &Options,
    (now, person): (u64, bool),
) -> Result<Report, HarnessError> {
    let (open, warning) = in_flight(root);
    if open && !(options.force && person) {
        return Ok(held(options, warning));
    }
    // Finding S10: proposals rest on the ledger, so a broken chain or a truncated kind file
    // stops the run instead of feeding it altered evidence.
    let (faults, _) = crate::ledger::verify_chain(root);
    if !faults.is_empty() {
        let mut lines: Vec<String> = faults
            .iter()
            .map(|fault| format!("improve: ledger: {fault}"))
            .collect();
        lines.push(format!(
            "improve: the ledger does not verify ({} faults); no proposal written. Run \
             `harness ledger verify` and find out who changed it",
            faults.len()
        ));
        return Ok(Report {
            lines,
            code: ExitCode::Failed,
        });
    }
    // An agent's own `note` records are not evidence.
    let lines: Vec<crate::ledger::Line> = crate::ledger::read_all(root)
        .into_iter()
        .filter(|line| line.kind != crate::ledger::NOTE)
        .filter(|line| {
            options
                .since
                .as_ref()
                .is_none_or(|since| line.entry.ts.as_str() >= since.as_str())
        })
        .collect();
    let folder = root.join(PROPOSALS);
    // The runner records no outcome for a planted fault. A proposal only asks
    // for the test. Keep retirement pending until we can verify its result.
    let found = ladder::climb(&lines, &|_| false);
    let mut report = found.seen_once.clone();
    let mut written = 0;
    let workspace = root.join(crate::workspace::FILE).is_file();
    for candidate in &found.candidates {
        let mut slug = candidate.slug();
        if workspace {
            // Keep repository names out of paths. Different repositories often share rule IDs.
            let digest = crate::sha256::hex(candidate.repo.as_bytes());
            slug.push('-');
            slug.push_str(&digest[..16]);
        }
        if written >= options.max {
            report.push(format!(
                "improve: --max {} reached; {slug} left",
                options.max
            ));
            break;
        }
        if has_proposal(&folder, &slug) {
            report.push(format!("improve: {slug} has a proposal already"));
            if candidate.rung == ladder::Rung::Planted {
                report.push(format!(
                    "improve: keep {} pending evidence from the planted test",
                    candidate.rule
                ));
            }
            continue;
        }
        let path = write(&folder, &slug, candidate, now)?;
        report.push(format!("improve: wrote {}", path.display()));
        written += 1;
    }
    report.push(format!(
        "improve: {} records read, {} candidates, {written} proposals written",
        lines.len(),
        found.candidates.len()
    ));
    report.extend(warning);
    Ok(Report {
        lines: report,
        code: ExitCode::Success,
    })
}

fn write(
    folder: &Path,
    slug: &str,
    candidate: &ladder::Candidate,
    now: u64,
) -> Result<PathBuf, HarnessError> {
    let date: String = crate::clock::utc_time(now).chars().take(10).collect();
    let path = folder.join(format!("{date}-{slug}.md"));
    let failed = |error: std::io::Error| HarnessError::Environment {
        what: format!("cannot write {}: {error}", path.display()),
        install: "check that docs/harness/proposals is writable".to_owned(),
    };
    std::fs::create_dir_all(folder).map_err(failed)?;
    std::fs::write(&path, proposal::text(candidate, now)).map_err(failed)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use crate::ledger::{Class, Entry};

    const NOW: u64 = 1_795_000_000;

    fn record(root: &Path, class: Class, rule: &str) {
        let mut entry = Entry::new("verify", "unit", class, NOW);
        // The positive controls represent independent tasks.
        entry.session = Some(format!("task-{}", crate::ledger::read_all(root).len()));
        entry.repo = "repo-a".to_owned();
        entry.rules = vec![rule.to_owned()];
        entry.summary = "exit 1".to_owned();
        crate::ledger::append(root, &entry).unwrap();
    }

    fn options() -> Options {
        parse(&[]).unwrap()
    }

    #[test]
    fn two_failures_of_one_class_give_one_proposal_once() {
        let fixture = Fixture::new("improve_two_failures");
        let root = fixture.root();
        record(root, Class::TestFail, "QM-38");
        let once = run_in(root, &options(), (NOW, false)).unwrap();
        assert!(once.lines[0].contains("seen once"), "{:?}", once.lines);
        record(root, Class::TestFail, "QM-38");
        let twice = run_in(root, &options(), (NOW, false)).unwrap();
        let path = root
            .join(PROPOSALS)
            .join("2026-11-18-rule-test-fail-qm-38.md");
        assert_eq!(twice.lines[0], format!("improve: wrote {}", path.display()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("Tier: T2"), "{text}");
        assert!(text.contains("verify.jsonl:2"), "{text}");
        assert!(text.contains("Check on 2026-12-02"), "{text}");
        let again = run_in(root, &options(), (NOW, false)).unwrap();
        assert!(
            again.lines[0].ends_with("has a proposal already"),
            "{:?}",
            again.lines
        );
    }

    #[test]
    fn max_caps_the_proposals_and_since_drops_old_records() {
        let fixture = Fixture::new("improve_max_since");
        let root = fixture.root();
        for rule in ["QM-1", "QM-1", "QM-2", "QM-2"] {
            record(root, Class::TestFail, rule);
        }
        let capped = parse(&["--max".to_owned(), "1".to_owned()]).unwrap();
        let report = run_in(root, &capped, (NOW, false)).unwrap();
        assert!(
            report.lines[1].starts_with("improve: --max 1 reached"),
            "{:?}",
            report.lines
        );
        let later = parse(&["--since".to_owned(), "2026-12-01".to_owned()]).unwrap();
        let none = run_in(root, &later, (NOW, false)).unwrap();
        assert_eq!(
            none.lines,
            ["improve: 0 records read, 0 candidates, 0 proposals written"]
        );
        parse(&["--since".to_owned(), "yesterday".to_owned()]).unwrap_err();
    }

    #[test]
    fn an_open_change_in_flight_blocks_agents_but_not_a_person_with_force() {
        let fixture = Fixture::new("improve_in_flight");
        let root = fixture.root();
        record(root, Class::Fmt, "QM-05");
        record(root, Class::Fmt, "QM-05");
        fixture.write(
            IN_FLIGHT,
            "# In flight\n\n- proposals/x.md\n  Status: open\n",
        );
        let blocked = run_in(root, &options(), (NOW, false)).unwrap();
        assert_eq!(blocked.code, ExitCode::Failed);
        let forced = Options {
            force: true,
            ..options()
        };
        let agent = run_in(root, &forced, (NOW, false)).unwrap();
        assert!(
            agent.lines[0].contains("needs a person"),
            "{:?}",
            agent.lines
        );
        let person = run_in(root, &forced, (NOW, true)).unwrap();
        assert_eq!(person.code, ExitCode::Success);
        let text =
            std::fs::read_to_string(root.join(PROPOSALS).join("2026-11-18-gate-fmt-qm-05.md"))
                .unwrap();
        assert!(text.contains("Tier: T3"), "{text}");
        fixture.write(IN_FLIGHT, "# In flight\n\nStatus: closed\n");
        assert!(!in_flight(root).0);
    }

    /// Finding S10: a broken ledger stops `improve`, and an agent's notes are no evidence.
    #[test]
    fn a_broken_ledger_stops_improve_and_notes_are_no_evidence() {
        let fixture = Fixture::new("improve_broken_ledger");
        let root = fixture.root();
        for _ in 0..2 {
            let mut note = Entry::new(crate::ledger::NOTE, "unit", Class::TestFail, NOW);
            note.rules = vec!["QM-38".to_owned()];
            crate::ledger::append(root, &note).unwrap();
        }
        let notes = run_in(root, &options(), (NOW, false)).unwrap();
        assert_eq!(
            notes.lines,
            ["improve: 0 records read, 0 candidates, 0 proposals written"]
        );
        record(root, Class::TestFail, "QM-38");
        record(root, Class::TestFail, "QM-38");
        let path = root.join(".harness/ledger/verify.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let first = text
            .lines()
            .next()
            .map_or_else(String::new, |line| format!("{line}\n"));
        std::fs::write(&path, first).unwrap();
        let report = run_in(root, &options(), (NOW, false)).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert!(
            report.lines[0].contains("truncated: 1 lines, the anchor records 2"),
            "{:?}",
            report.lines
        );
        assert!(!root.join(PROPOSALS).exists());
    }

    /// Review finding 12: a branch that closes the in-flight entry in its working tree is still
    /// held by the merge base's copy; with no git the working tree is read, with a warning.
    #[test]
    fn the_merge_base_in_flight_entry_holds_a_branch() {
        let fixture = Fixture::new("improve_in_flight_merge_base");
        let root = fixture.root();
        fixture.git_init();
        fixture.write(
            IN_FLIGHT,
            "# In flight\n\n- proposals/x.md\n  Status: open\n",
        );
        fixture.commit("first");
        fixture.commit("second");
        fixture.git(&["checkout", "--quiet", "-b", "feat/x"]);
        fixture.write(IN_FLIGHT, "# In flight\n");
        fixture.commit("close it");
        let blocked = run_in(root, &options(), (NOW, false)).unwrap();
        assert_eq!(blocked.code, ExitCode::Failed, "{:?}", blocked.lines);
        let plain = Fixture::new("improve_in_flight_no_git");
        plain.write(IN_FLIGHT, "# In flight\n");
        let (open, warning) = in_flight(plain.root());
        assert!(!open);
        assert!(
            warning.is_some_and(|text| text.contains("no git")),
            "a no-git read warns"
        );
    }

    /// Finding S11: an agent session cannot pass as a person, even at a terminal.
    #[test]
    fn agent_variables_mark_an_agent_session() {
        let vars = |keys: &[&str]| -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
            keys.iter().map(|key| ((*key).into(), "1".into())).collect()
        };
        for key in ["CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CODEX_SANDBOX"] {
            assert!(crate::agent::session(&vars(&["HOME", key])), "{key}");
        }
        assert!(!crate::agent::session(&vars(&[
            "HOME",
            "PATH",
            "CLAUDE_HOME"
        ])));
    }
}
