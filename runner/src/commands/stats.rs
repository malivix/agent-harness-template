//! `harness stats [--since YYYY-MM-DD]`: the measures of design D-7 item 7, report only.
//!
//! - interventions per merged pull request: owner-queue items plus `blocked` records, over the
//!   squash-merged pull requests on `HEAD` (first-parent commits whose subject ends `(#N)`), summed
//!   over the git repos of a workspace;
//! - questions per session and denials (`policy-deny`) per session, over the sessions the ledger
//!   names;
//! - failures by class.
//!
//! A rate whose denominator is below [`MIN_N`] prints "not enough data" with the count, never a
//! number (a min-n guard for small samples).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::ledger::{Class, Line};

/// The smallest sample a rate is printed for.
pub(super) const MIN_N: usize = 10;

const USAGE: &str = "usage: harness stats [--since <YYYY-MM-DD>]";

/// Runs the command.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let since = match args {
        [] => None,
        [flag, date] if flag == "--since" => Some(date.as_str()),
        _ => return Err(HarnessError::Usage(USAGE.to_owned())),
    };
    let root = super::ledger_cmd::here()?;
    let lines: Vec<Line> = crate::ledger::read_all(&root)
        .into_iter()
        .filter(|line| since.is_none_or(|since| line.entry.ts.as_str() >= since))
        .collect();
    let merged = merged_prs(&root, since);
    Ok(Report {
        lines: measures(&lines, merged),
        code: ExitCode::Success,
    })
}

/// `numerator / denominator` to two places, or "not enough data" below [`MIN_N`].
fn rate(numerator: usize, denominator: usize) -> String {
    if denominator < MIN_N {
        return format!("not enough data (n={denominator}, need {MIN_N})");
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "ledger counts stay far below 2^52"
    )]
    let value = numerator as f64 / denominator as f64;
    format!("{value:.2} (n={denominator})")
}

/// The report lines for `lines` and `merged` pull requests.
fn measures(lines: &[Line], merged: usize) -> Vec<String> {
    let count = |class: Class| {
        lines
            .iter()
            .filter(|line| line.entry.class == class)
            .count()
    };
    let interventions = count(Class::OwnerItem) + count(Class::Blocked);
    let sessions: BTreeSet<&str> = lines
        .iter()
        .filter_map(|line| line.entry.session.as_deref())
        .collect();
    let mut by_class: BTreeMap<Class, usize> = BTreeMap::new();
    for line in lines.iter().filter(|line| line.entry.class.is_failure()) {
        *by_class.entry(line.entry.class).or_default() += 1;
    }
    let failures: usize = by_class.values().sum();
    let mut report = vec![
        format!(
            "interventions per merged PR: {} ({interventions} interventions, {merged} merged PRs)",
            rate(interventions, merged)
        ),
        format!(
            "questions per session: {}",
            rate(count(Class::Question), sessions.len())
        ),
        format!(
            "denials per session: {}",
            rate(count(Class::PolicyDeny), sessions.len())
        ),
    ];
    let guard = if failures < MIN_N {
        format!("; not enough data for shares (n={failures}, need {MIN_N})")
    } else {
        String::new()
    };
    report.push(format!("failures by class: {failures} records{guard}"));
    for (class, n) in by_class {
        report.push(format!("  {}: {n}", class.name()));
    }
    report
}

/// The squash-merged pull requests on `HEAD` since `since`, in the root's git repo or in each
/// git repo of a workspace. A repo git cannot read counts 0.
fn merged_prs(root: &Path, since: Option<&str>) -> usize {
    let repos: Vec<std::path::PathBuf> = match crate::workspace::Workspace::load(root) {
        Ok(workspace) if root.join(crate::workspace::FILE).is_file() => workspace
            .repos()
            .into_iter()
            .filter(|repo| repo.git)
            .map(|repo| repo.dir)
            .collect(),
        _ => vec![root.to_path_buf()],
    };
    repos.iter().map(|repo| merged_in(repo, since)).sum()
}

fn merged_in(repo: &Path, since: Option<&str>) -> usize {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .args(["log", "--first-parent", "--format=%s"]);
    if let Some(since) = since {
        command.arg(format!("--since={since}"));
    }
    let Ok(output) = command.output() else {
        return 0;
    };
    if !output.status.success() {
        return 0;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|subject| is_pr_subject(subject))
        .count()
}

/// True for a squash-merge subject: it ends with `(#<digits>)`.
fn is_pr_subject(subject: &str) -> bool {
    subject
        .trim_end()
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once("(#"))
        .is_some_and(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Entry;

    fn line(class: Class, session: &str) -> Line {
        let mut entry = Entry::new("verify", "x", class, 1_795_000_000);
        entry.session = Some(session.to_owned());
        Line {
            kind: "verify".to_owned(),
            number: 1,
            entry,
        }
    }

    #[test]
    fn small_samples_say_not_enough_data() {
        let lines = vec![
            line(Class::Question, "s1"),
            line(Class::TestFail, "s1"),
            line(Class::TestFail, "s2"),
            line(Class::Run, "s2"),
        ];
        let report = measures(&lines, 3);
        assert_eq!(
            report[0],
            "interventions per merged PR: not enough data (n=3, need 10) (0 interventions, 3 merged PRs)"
        );
        assert_eq!(
            report[1],
            "questions per session: not enough data (n=2, need 10)"
        );
        assert_eq!(
            report[3],
            "failures by class: 2 records; not enough data for shares (n=2, need 10)"
        );
        assert_eq!(report[4], "  test-fail: 2");
    }

    #[test]
    fn rates_print_at_ten_or_more() {
        let mut lines: Vec<Line> = (0..10)
            .map(|n| line(Class::Run, &format!("s{n}")))
            .collect();
        lines.push(line(Class::PolicyDeny, "s1"));
        lines.push(line(Class::Blocked, "s1"));
        lines.push(line(Class::OwnerItem, "s2"));
        let report = measures(&lines, 20);
        assert_eq!(
            report[0],
            "interventions per merged PR: 0.10 (n=20) (2 interventions, 20 merged PRs)"
        );
        assert_eq!(report[2], "denials per session: 0.10 (n=10)");
    }

    #[test]
    fn pr_subjects_end_with_a_number() {
        assert!(is_pr_subject("fix(cli): x (#141)"));
        assert!(!is_pr_subject("fix(cli): x (#)"));
        assert!(!is_pr_subject("fix(cli): x #141"));
        assert!(!is_pr_subject("fix: (#14a)"));
    }
}
