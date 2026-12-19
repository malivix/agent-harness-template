//! `harness stats [--since YYYY-MM-DD]`: the measures of design D-7 item 7, report only.
//!
//! The report uses local runner records. An agent can give a note any class, so notes cannot
//! supply events or sessions. An owner queue item gives no evidence that the owner saw it.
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

pub(super) const USAGE: &str = "usage: harness stats [--since <YYYY-MM-DD>]";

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
        .filter(|line| line.kind != crate::ledger::NOTE)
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
    let queued = count(Class::OwnerItem);
    let blocked = count(Class::Blocked);
    let questions = count(Class::Question);
    let interventions = queued + blocked;
    let mut sessions = BTreeSet::new();
    let mut unnamed = 0;
    let mut named_questions = 0;
    let mut named_denials = 0;
    let mut by_class: BTreeMap<Class, usize> = BTreeMap::new();
    for line in lines {
        let class = line.entry.class;
        if class.is_failure() {
            *by_class.entry(class).or_default() += 1;
        }
        if let Some(id) = line.entry.session.as_deref().filter(|id| !id.is_empty()) {
            sessions.insert(id);
            named_questions += usize::from(class == Class::Question);
            named_denials += usize::from(class == Class::PolicyDeny);
        } else {
            unnamed += 1;
        }
    }
    let failures: usize = by_class.values().sum();
    let mut report = vec![
        format!(
            "interventions per merged PR: {} ({interventions} interventions, {merged} merged PRs)",
            rate(interventions, merged)
        ),
        format!(
            "questions per session: {}",
            rate(named_questions, sessions.len())
        ),
        format!(
            "denials per session: {}",
            rate(named_denials, sessions.len())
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
    report.push(format!(
        "Local runner records: {}. Records without a session: {unnamed}.",
        lines.len()
    ));
    report.push(format!(
        "Interventions count queue entries ({queued}) and blocked reports ({blocked})."
    ));
    report.push(format!(
        "Questions formatted: {questions}. Only named sessions contribute to session rates. Owner contact is unknown."
    ));
    report.push(
        "PR counts use distinct numbers per repository from local Git history. Forge results are unknown."
            .to_owned(),
    );
    report
}

/// Each Git repository has its own sequence of PR numbers.
fn merged_prs(root: &Path, since: Option<&str>) -> usize {
    let repos: BTreeSet<std::path::PathBuf> = match crate::workspace::Workspace::load(root) {
        Ok(workspace) if root.join(crate::workspace::FILE).is_file() => workspace
            .repos()
            .into_iter()
            .filter(|repo| repo.git)
            .map(|repo| repo.dir)
            .collect(),
        _ => BTreeSet::from([root.to_path_buf()]),
    };
    repos.iter().map(|repo| merged_in(repo, since)).sum()
}

fn merged_in(repo: &Path, since: Option<&str>) -> usize {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .args(["log", "--first-parent", "--format=%P%x09%s"]);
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
        .filter_map(pr_number)
        .collect::<BTreeSet<_>>()
        .len()
}

/// Accept the merge prefix only on a two-parent commit. A squash subject ends in `(#N)`.
fn pr_number(line: &str) -> Option<u64> {
    let (parents, subject) = line.split_once('\t')?;
    let number = if let Some(rest) = subject.strip_prefix("Merge pull request #") {
        if parents.split_ascii_whitespace().count() != 2 {
            return None;
        }
        rest.split_ascii_whitespace().next()?
    } else {
        subject.trim_end().strip_suffix(')')?.rsplit_once("(#")?.1
    };
    if !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse().ok().filter(|n| *n > 0)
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
        let is_pr_subject = |subject: &str| pr_number(&format!("parent\t{subject}")).is_some();
        assert!(is_pr_subject("fix(cli): x (#141)"));
        assert!(!is_pr_subject("fix(cli): x (#)"));
        assert!(!is_pr_subject("fix(cli): x #141"));
        assert!(!is_pr_subject("fix: (#14a)"));
    }
}
