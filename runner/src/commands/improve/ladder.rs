//! The promotion ladder of design D-7 item 3, applied to ledger records.
//!
//! | Seen | Candidate | Tier |
//! | --- | --- | --- |
//! | a cause once | fix it (printed, no proposal) | - |
//! | repeated attempts on one clean commit | reproduce the failure | T2 |
//! | a cause twice, mechanical class | gate | T3 |
//! | a cause twice, a finding with a value and a limit | ratchet | T3 |
//! | a cause twice, `flaky` | fix the flaky step | T2 |
//! | a cause twice, any other class | rule or report-stage check | T2 |
//! | a step had 10+ clean results only | planted test | T2 |
//! | the same, and the step missed a verified planted fault | retirement | T3 |
//!
//! Group by repository, class and rule ID (step ID if the record names no rule). A proposal
//! whose target matches a core or protected path is T3 whatever its rung ([`path_tier`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::ledger::{Class, Line};

/// The fewest runs of a step before "never failed" means something.
pub(super) const MIN_RUNS: usize = 10;

/// The rung of the ladder a candidate sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rung {
    /// Mechanical cause seen twice: make it a gate.
    Gate,
    /// Directional measure seen twice: make it a ratchet.
    Ratchet,
    /// Cause seen twice: write a rule or a report-stage check.
    Rule,
    /// A step failed and passed on one commit, twice.
    Flaky,
    /// A check never seen failing: plant a violation it must catch.
    Planted,
    /// A verified planted fault escaped detection. Consider retirement.
    Retire,
    /// A retry on a single known commit warrants a reproduction, not a new rule.
    Reproduce,
}

impl Rung {
    /// The word used in slugs and headings.
    #[must_use]
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Gate => "gate",
            Self::Ratchet => "ratchet",
            Self::Rule => "rule",
            Self::Flaky => "flaky",
            Self::Planted => "planted-test",
            Self::Retire => "retire",
            Self::Reproduce => "reproduce",
        }
    }

    /// The tier of the rung alone: T3 for gates and thresholds, T2 for report-stage items.
    #[must_use]
    pub(super) fn tier(self) -> &'static str {
        match self {
            Self::Gate | Self::Ratchet | Self::Retire => "T3",
            Self::Rule | Self::Flaky | Self::Planted | Self::Reproduce => "T2",
        }
    }

    /// The file the change would edit.
    #[must_use]
    pub(super) fn target(self) -> &'static str {
        match self {
            Self::Gate | Self::Retire => "harness/gates.toml",
            Self::Ratchet => "harness/quality.toml",
            Self::Rule | Self::Flaky => "docs/harness/report-stage.md",
            Self::Planted => "tests/planted/",
            Self::Reproduce => "docs/harness/reproductions/",
        }
    }
}

/// One candidate change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Candidate {
    /// The repository whose evidence supports this proposal.
    pub(super) repo: String,
    /// Its rung.
    pub(super) rung: Rung,
    /// The class of the cause, or `run` for a step-level candidate.
    pub(super) class: Class,
    /// The rule ID or step ID it is about.
    pub(super) rule: String,
    /// The ledger lines that are its evidence, as `<kind>.jsonl:<line>` with the summary.
    pub(super) evidence: Vec<String>,
    /// How many records back it.
    pub(super) count: usize,
}

impl Candidate {
    /// The slug of its proposal file, without the date.
    #[must_use]
    pub(super) fn slug(&self) -> String {
        let raw = format!("{}-{}-{}", self.rung.name(), self.class.name(), self.rule);
        raw.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .split('-')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    }
}

/// What the ladder found: the candidates, best first, and the causes seen once (fix them).
#[derive(Debug, Default)]
pub(super) struct Found {
    /// The candidates in rung order, then by count, most first.
    pub(super) candidates: Vec<Candidate>,
    /// One line per cause seen once.
    pub(super) seen_once: Vec<String>,
}

fn evidence_line(line: &Line) -> String {
    let scope = match (&line.entry.head, &line.entry.session) {
        (Some(head), _) => format!("commit {head}"),
        (None, Some(_)) => "session only".to_owned(),
        (None, None) => "identity unknown".to_owned(),
    };
    format!(
        "{}.jsonl:{} ({} {} {}: {}, {scope})",
        line.kind,
        line.number,
        line.entry.ts,
        line.entry.repo,
        line.entry.check,
        line.entry.summary
    )
}

/// Prefer the clean commit. A session is a proxy when no commit is available.
fn identity(line: &Line) -> Option<(&'static str, &str)> {
    let present = |name: &&str| !name.trim().is_empty();
    line.entry
        .head
        .as_deref()
        .filter(present)
        .map(|id| ("commit", id))
        .or_else(|| {
            line.entry
                .session
                .as_deref()
                .filter(present)
                .map(|id| ("session", id))
        })
}

/// Apply the ladder. A missed fault needs independent evidence from a planted test.
#[must_use]
pub(super) fn climb(lines: &[Line], missed_fault: &dyn Fn(&str) -> bool) -> Found {
    let mut found = Found::default();
    let mut causes: BTreeMap<(&str, Class, String), Vec<&Line>> = BTreeMap::new();
    for line in lines.iter().filter(|line| line.entry.class.is_failure()) {
        let rules = if line.entry.rules.is_empty() {
            vec![line.entry.check.clone()]
        } else {
            line.entry.rules.clone()
        };
        for rule in rules {
            causes
                .entry((&line.entry.repo, line.entry.class, rule))
                .or_default()
                .push(line);
        }
    }
    for ((repo, class, rule), mut attempts) in causes {
        let total = attempts.len();
        attempts.retain(|line| identity(line).is_some());
        if total > attempts.len() {
            found.seen_once.push(format!(
                "{repo} {rule}: identity unknown for {} records, excluded from promotion",
                total - attempts.len()
            ));
        }
        if attempts.is_empty() {
            continue;
        }
        let mut keys = BTreeSet::new();
        let seen: Vec<_> = attempts
            .iter()
            .copied()
            .filter(|line| keys.insert(identity(line)))
            .collect();
        if seen.len() == 1 && attempts.len() > 1 && seen[0].entry.head.is_some() {
            found.candidates.push(Candidate {
                repo: repo.to_owned(),
                rung: Rung::Reproduce,
                class,
                rule,
                evidence: attempts
                    .iter()
                    .take(2)
                    .map(|line| evidence_line(line))
                    .collect(),
                count: attempts.len(),
            });
            continue;
        }
        if seen.len() < 2 {
            found
                .seen_once
                .push(format!("{} {rule}: seen once; fix the cause", class.name()));
            continue;
        }
        let rung = if class == Class::Flaky {
            Rung::Flaky
        } else if class.is_mechanical() {
            Rung::Gate
        } else if seen.iter().any(|line| line.entry.measured) {
            Rung::Ratchet
        } else {
            Rung::Rule
        };
        found.candidates.push(Candidate {
            repo: repo.to_owned(),
            rung,
            class,
            rule,
            evidence: seen.iter().map(|line| evidence_line(line)).collect(),
            count: seen.len(),
        });
    }
    found.candidates.extend(quiet_steps(lines, missed_fault));
    found
        .candidates
        .sort_by(|a, b| a.rung.cmp(&b.rung).then(b.count.cmp(&a.count)));
    found
}

/// Runs, failed runs and the first evidence lines of one step.
type Tally = (usize, usize, Vec<String>);

/// Only verified, clean outcomes qualify. A retirement candidate also needs
/// evidence that the check missed the planted fault.
fn quiet_steps(lines: &[Line], missed_fault: &dyn Fn(&str) -> bool) -> Vec<Candidate> {
    let mut runs: BTreeMap<(String, String), Tally> = BTreeMap::new();
    for line in lines.iter().filter(|line| line.entry.class == Class::Run) {
        for (step, end) in &line.entry.steps {
            let slot = runs
                .entry((line.entry.repo.clone(), step.clone()))
                .or_default();
            slot.0 += 1;
            // A legacy "pass" can include findings. Require explicit evidence.
            slot.1 += usize::from(end != "clean");
            if slot.2.len() < 3 {
                slot.2.push(evidence_line(line));
            }
        }
    }
    runs.into_iter()
        .filter(|(_, (ran, failed, _))| *ran >= MIN_RUNS && *failed == 0)
        .map(|((repo, step), (ran, _, evidence))| Candidate {
            repo,
            rung: if missed_fault(&step) {
                Rung::Retire
            } else {
                Rung::Planted
            },
            class: Class::Run,
            rule: step,
            evidence,
            count: ran,
        })
        .collect()
}

/// The protected paths that make a proposal T3 on top of the core paths of the runner: the
/// critical list of `harness/policy.toml` and its owner-approval groups.
pub(super) const PROTECTED: &[&str] = &[
    "harness/**",
    "docs/standards/**",
    "AGENTS.md",
    "CLAUDE.md",
    ".claude/rules/**",
    ".claude/settings.json",
    ".agents/agents/**",
    ".codex/**",
    ".github/workflows/**",
    ".github/CODEOWNERS",
    "CODEOWNERS",
    ".githooks/**",
    "packs/**",
];

/// `"T3"` with the reason when `target` is a core path of the runner or a protected path, else
/// `None`.
#[must_use]
pub(super) fn path_tier(target: &str) -> Option<String> {
    let core = crate::checks::protected_diff::core_globs("runner", &[]);
    if core
        .iter()
        .any(|glob| crate::walk::glob_matches(glob, target))
    {
        return Some(format!(
            "{target} is a core path: the judge of every change"
        ));
    }
    PROTECTED
        .iter()
        .any(|glob| crate::walk::glob_matches(glob, target))
        .then(|| format!("{target} is a protected path"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Entry;

    fn line(number: usize, class: Class, check: &str, rules: &[&str]) -> Line {
        let mut entry = Entry::new("verify", check, class, 1_795_000_000);
        entry.session = Some(format!("task-{number}"));
        entry.repo = "repo-a".to_owned();
        entry.rules = rules.iter().map(|rule| (*rule).to_owned()).collect();
        entry.summary = "exit 1".to_owned();
        Line {
            kind: "verify".to_owned(),
            number,
            entry,
        }
    }

    fn run(number: usize, steps: &[(&str, &str)]) -> Line {
        let mut line = line(number, Class::Run, "fast", &[]);
        line.kind = "run".to_owned();
        line.entry.steps = steps
            .iter()
            .map(|(step, end)| ((*step).to_owned(), (*end).to_owned()))
            .collect();
        line
    }

    #[test]
    fn retries_are_not_independent_failures() {
        let mut first = line(1, Class::TestFail, "unit", &["QM-38"]);
        first.entry.session = Some("task".into());
        let mut retry = first.clone();
        retry.number = 2;
        let mut lines = vec![first, retry];
        let same = climb(&lines, &|_| false);
        assert!(same.candidates.is_empty(), "{same:?}");
        assert_eq!(same.seen_once.len(), 1);
        let mut other = lines[0].clone();
        other.number = 3;
        other.entry.repo = "repo-b".into();
        lines.push(other);
        assert_eq!(climb(&lines, &|_| false).candidates, Vec::new());
        let mut distinct = lines[0].clone();
        distinct.number = 4;
        distinct.entry.session = Some("other-task".into());
        lines.push(distinct);
        let found = climb(&lines, &|_| false);
        assert_eq!(found.candidates.len(), 1);
        assert_eq!(found.candidates[0].rung, Rung::Rule);
        assert_eq!(found.candidates[0].count, 2);
        assert!(found.candidates[0].evidence[1].starts_with("verify.jsonl:4 "));
    }

    #[test]
    fn twice_seen_causes_climb_by_class() {
        let lines = vec![
            line(1, Class::TestFail, "unit", &["QM-38"]),
            line(2, Class::TestFail, "unit", &["QM-38"]),
            line(3, Class::Fmt, "fmt", &["QM-05"]),
            line(4, Class::Fmt, "fmt", &["QM-05"]),
            line(5, Class::Lint, "lint", &["QM-07"]),
        ];
        let found = climb(&lines, &|_| false);
        let rungs: Vec<(Rung, &str)> = found
            .candidates
            .iter()
            .map(|candidate| (candidate.rung, candidate.rule.as_str()))
            .collect();
        assert_eq!(rungs, [(Rung::Gate, "QM-05"), (Rung::Rule, "QM-38")]);
        assert_eq!(found.seen_once, ["lint QM-07: seen once; fix the cause"]);
        assert_eq!(found.candidates[1].evidence.len(), 2);
        assert!(found.candidates[1].evidence[0].starts_with("verify.jsonl:1 ("));
        assert_eq!(found.candidates[1].slug(), "rule-test-fail-qm-38");
    }

    #[test]
    fn measured_causes_become_ratchets_and_flaky_stays_t2() {
        let mut first = line(1, Class::Lint, "size", &["QM-11"]);
        first.entry.class = Class::TestFail;
        first.entry.measured = true;
        let mut second = first.clone();
        second.number = 2;
        second.entry.session = Some("task-2".into());
        let flaky = [
            line(3, Class::Flaky, "unit", &[]),
            line(4, Class::Flaky, "unit", &[]),
        ];
        let mut lines = vec![first, second];
        lines.extend(flaky);
        let found = climb(&lines, &|_| false);
        assert_eq!(found.candidates[0].rung, Rung::Ratchet);
        assert_eq!(found.candidates[0].rung.tier(), "T3");
        assert_eq!(found.candidates[1].rung, Rung::Flaky);
        assert_eq!(found.candidates[1].rule, "unit");
        assert_eq!(found.candidates[1].rung.tier(), "T2");
    }

    #[test]
    fn quiet_steps_need_ten_runs_then_planted_then_retire() {
        let nine: Vec<Line> = (1..=9).map(|n| run(n, &[("unit", "clean")])).collect();
        assert_eq!(climb(&nine, &|_| false).candidates, Vec::new());
        let mut ten = nine;
        ten.push(run(10, &[("unit", "clean"), ("lint", "fail")]));
        let found = climb(&ten, &|_| false);
        assert_eq!(found.candidates.len(), 1);
        assert_eq!(found.candidates[0].rung, Rung::Planted);
        assert_eq!(found.candidates[0].count, 10);
        let again = climb(&ten, &|step| step == "unit");
        assert_eq!(again.candidates[0].rung, Rung::Retire);
        assert_eq!(again.candidates[0].rung.tier(), "T3");
    }

    #[test]
    fn core_and_protected_targets_are_t3() {
        assert!(
            path_tier("runner/src/verify/plan.rs")
                .unwrap()
                .contains("core path")
        );
        assert!(path_tier("runner/src/checks/commits.rs").is_some());
        assert!(path_tier("harness/gates.toml").is_some());
        assert!(
            path_tier("docs/standards/code.md")
                .unwrap()
                .contains("protected")
        );
        assert_eq!(path_tier("docs/harness/report-stage.md"), None);
        assert_eq!(path_tier("tests/planted/"), None);
    }
}
