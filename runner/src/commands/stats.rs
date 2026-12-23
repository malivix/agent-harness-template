//! `harness stats [--since YYYY-MM-DD]`: speed, quality and owner time, from local Git history and
//! the runner's own records. A report only: a number that decides a merge gets gamed.
//!
//! Each number has a pair that shows when it was bought at a cost: speed with the share of
//! changes that needed a fix. A rate below [`MIN_N`] cases prints "not enough data".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::ledger::{Class, Line};

/// The smallest sample a rate is printed for.
const MIN_N: usize = 10;

/// A fix in this time after a merge counts against the change that it repairs.
const FIX_WINDOW: u64 = 7 * DAY;
const DAY: u64 = 24 * 60 * 60;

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
    let mut merged = Merged::default();
    for repo in repos(&root) {
        merged.add(&repo, &changes(&repo, since), crate::clock::now());
    }
    Ok(Report {
        lines: measures(&lines, &merged),
        code: ExitCode::Success,
    })
}

/// A percentage, or "not enough data" below [`MIN_N`].
fn share(part: usize, whole: usize) -> String {
    if whole < MIN_N {
        return format!("not enough data (n={whole}, need {MIN_N})");
    }
    format!("{} % (n={whole})", part * 100 / whole)
}

/// The report lines.
fn measures(lines: &[Line], merged: &Merged) -> Vec<String> {
    let count = |class: Class| {
        lines
            .iter()
            .filter(|line| line.entry.class == class)
            .count()
    };
    let (queued, blocked) = (count(Class::OwnerItem), count(Class::Blocked));
    let mut waits: Vec<u64> = lines
        .iter()
        .filter(|line| line.entry.check == "fast")
        .filter_map(|line| line.entry.wall_ms)
        .collect();
    waits.sort_unstable();
    let wait = if waits.len() < MIN_N {
        share(0, waits.len())
    } else {
        let at = |percent: usize| {
            waits
                .get((waits.len() - 1) * percent / 100)
                .map_or(0, |ms| ms / 1000)
        };
        format!(
            "median {} s, slowest 5 % above {} s (n={})",
            at(50),
            at(95),
            waits.len()
        )
    };
    let mut report = vec![
        format!(
            "merged changes: {} on {} days",
            merged.changes,
            merged.days.len()
        ),
        format!("wait for `verify fast`: {wait}"),
        format!(
            "fixed within 7 days of the merge: {}",
            share(merged.repaired, merged.settled)
        ),
        format!("owner items and blocked reports: {}", queued + blocked),
    ];
    let mut steps: BTreeMap<&str, usize> = BTreeMap::new();
    for line in lines.iter().filter(|line| line.entry.class.is_failure()) {
        *steps.entry(&line.entry.check).or_default() += 1;
    }
    let mut steps: Vec<(usize, &str)> = steps.into_iter().map(|(step, n)| (n, step)).collect();
    steps.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let worst: Vec<String> = steps
        .iter()
        .take(8)
        .map(|(n, step)| format!("{step} {n}"))
        .collect();
    report.push(if worst.is_empty() {
        "failures by step: none".to_owned()
    } else {
        format!("failures by step: {}", worst.join(", "))
    });
    report.push(
        "From local records and Git history. CI results and owner messages are not in it."
            .to_owned(),
    );
    report
}

/// The checkouts to read: each Git repository of a workspace, else `root`.
fn repos(root: &Path) -> Vec<PathBuf> {
    match crate::workspace::Workspace::load(root) {
        Ok(workspace) if root.join(crate::workspace::FILE).is_file() => workspace
            .repos()
            .into_iter()
            .filter(|repo| repo.git)
            .map(|repo| repo.dir)
            .collect(),
        _ => vec![root.to_path_buf()],
    }
}

/// One first-parent commit of the default branch: a merged change.
#[derive(Debug, PartialEq, Eq)]
struct Change {
    id: String,
    parent: String,
    time: u64,
    repair: bool,
    /// The files that are not Markdown. A change of text alone has none.
    code: Vec<String>,
}

/// What the merged changes of all repositories add up to.
#[derive(Debug, Default)]
struct Merged {
    changes: usize,
    days: BTreeSet<u64>,
    /// Code changes that are no repair and are older than [`FIX_WINDOW`].
    settled: usize,
    /// Those of them with a line that a repair changed in that time.
    repaired: usize,
}

impl Merged {
    fn add(&mut self, repo: &Path, changes: &[Change], now: u64) {
        self.changes += changes.len();
        self.days
            .extend(changes.iter().map(|change| change.time / DAY));
        let settled: BTreeMap<&str, u64> = changes
            .iter()
            .filter(|change| {
                !change.repair && !change.code.is_empty() && change.time + FIX_WINDOW <= now
            })
            .map(|change| (change.id.as_str(), change.time))
            .collect();
        self.settled += settled.len();
        let mut repaired = BTreeSet::new();
        for repair in changes.iter().filter(|change| change.repair) {
            for id in blamed(repo, repair) {
                if let Some((id, time)) = settled.get_key_value(id.as_str())
                    && repair.time <= time + FIX_WINDOW
                {
                    repaired.insert(*id);
                }
            }
        }
        self.repaired += repaired.len();
    }
}

/// The newest commit of the default branch, else the checked-out one. A topic branch holds
/// changes that are not merged.
fn tip(repo: &Path) -> String {
    let default = crate::git::origin_head(repo).ok().flatten().or_else(|| {
        let gates = crate::config::gates::GatesFile::load(repo).ok()?;
        Some(gates.default_branch)
    });
    default
        .and_then(|default| crate::git::branch_commit(repo, &default).ok().flatten())
        .unwrap_or_else(|| "HEAD".to_owned())
}

/// The merged changes of `repo` since the date, newest first. None without Git.
fn changes(repo: &Path, since: Option<&str>) -> Vec<Change> {
    let tip = tip(repo);
    let since = since.map(|since| format!("--since={since}T00:00:00Z"));
    let mut args = vec![
        "log",
        "--first-parent",
        "-m",
        "--no-renames",
        "--name-only",
        "--format=%x00%H %P%x09%ct%x09%s",
    ];
    args.extend(since.as_deref());
    args.push(&tip);
    git(repo, &args).split('\0').filter_map(change).collect()
}

fn change(text: &str) -> Option<Change> {
    let mut lines = text.lines();
    let mut head = lines.next()?.splitn(3, '\t');
    let (mut ids, time, subject) = (head.next()?.split(' '), head.next()?, head.next()?);
    Some(Change {
        id: ids.next()?.to_owned(),
        parent: ids.next().unwrap_or_default().to_owned(),
        time: time.parse().ok()?,
        repair: ["fix", "revert", "Revert"].iter().any(|word| {
            subject
                .strip_prefix(word)
                .is_some_and(|rest| rest.starts_with(['(', ':', '!', ' ']))
        }),
        code: lines
            .filter(|file| !file.is_empty() && Path::new(file).extension() != Some("md".as_ref()))
            .map(str::to_owned)
            .collect(),
    })
}

/// The changes that wrote the lines that `repair` replaced or removed.
fn blamed(repo: &Path, repair: &Change) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    if repair.parent.is_empty() {
        return ids;
    }
    for file in &repair.code {
        let diff = git(
            repo,
            &[
                "diff",
                "--no-ext-diff",
                "--no-color",
                "--no-renames",
                "-U0",
                &repair.parent,
                &repair.id,
                "--",
                file,
            ],
        );
        let ranges: Vec<String> = diff.lines().filter_map(old_range).collect();
        if ranges.is_empty() {
            continue;
        }
        let mut args = vec!["blame", "--first-parent", "--root", "-l", "-s"];
        args.extend(ranges.iter().map(String::as_str));
        args.extend([repair.parent.as_str(), "--", file]);
        ids.extend(
            git(repo, &args)
                .lines()
                .filter_map(|line| line.split(' ').next())
                .map(str::to_owned),
        );
    }
    ids
}

/// The `-L` option for the old lines of a hunk header, such as `@@ -12,3 +12,4 @@`. A hunk that
/// only adds lines has none.
fn old_range(line: &str) -> Option<String> {
    let old = line.strip_prefix("@@ -")?.split(' ').next()?;
    let (start, count) = old.split_once(',').unwrap_or((old, "1"));
    (count != "0").then(|| format!("-L{start},+{count}"))
}

/// The output of git, or nothing when it fails: the report then counts no change.
fn git(repo: &Path, args: &[&str]) -> String {
    Command::new("git")
        .current_dir(repo)
        .args(["-c", "core.quotePath=false", "-c", "blame.ignoreRevsFile="])
        .args(["-c", "log.showSignature=false"])
        .args(args)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map_or_else(String::new, |output| {
            String::from_utf8_lossy(&output.stdout).into_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use crate::ledger::Entry;

    fn line(class: Class, check: &str, wall_ms: Option<u64>) -> Line {
        let mut entry = Entry::new("run", check, class, 1_795_000_000);
        entry.wall_ms = wall_ms;
        Line {
            kind: "run".to_owned(),
            number: 1,
            entry,
        }
    }

    #[test]
    fn small_samples_say_not_enough_data() {
        let report = measures(&[line(Class::Run, "fast", Some(9000))], &Merged::default());
        assert_eq!(
            report[1],
            "wait for `verify fast`: not enough data (n=1, need 10)"
        );
        assert_eq!(
            report[2],
            "fixed within 7 days of the merge: not enough data (n=0, need 10)"
        );
        assert_eq!(report[4], "failures by step: none");
    }

    #[test]
    fn the_report_gives_waits_shares_and_failures() {
        let mut lines: Vec<Line> = (1..=20)
            .map(|n| line(Class::Run, "fast", Some(n * 1000)))
            .collect();
        // A partial run has no time. The full tier is another wait.
        lines.push(line(Class::Run, "fast", None));
        lines.push(line(Class::Run, "full", Some(900_000)));
        lines.push(line(Class::Blocked, "blocked", None));
        lines.extend(
            [
                (Class::TestFail, "unit"),
                (Class::Timeout, "unit"),
                (Class::Lint, "lint"),
            ]
            .map(|(class, step)| line(class, step, None)),
        );
        let merged = Merged {
            changes: 30,
            days: BTreeSet::from([1, 2]),
            settled: 20,
            repaired: 5,
        };
        assert_eq!(
            measures(&lines, &merged)[..5],
            [
                "merged changes: 30 on 2 days",
                "wait for `verify fast`: median 10 s, slowest 5 % above 19 s (n=20)",
                "fixed within 7 days of the merge: 25 % (n=20)",
                "owner items and blocked reports: 1",
                "failures by step: unit 2, blocked 1, lint 1",
            ]
        );
    }

    /// A squash subject with no pull request number is a merged change too. Only a repair of the
    /// change's own lines counts, not one that adds lines to the same file.
    #[test]
    fn a_repair_counts_against_the_change_that_wrote_its_lines() {
        let fixture = Fixture::new("stats_repairs");
        fixture.git_init();
        fixture.write("a.rs", "one\ntwo\n");
        fixture.commit("feat: a");
        fixture.write("b.rs", "one\n");
        fixture.commit("feat: b (#2)");
        fixture.write("notes.md", "text\n");
        fixture.commit("docs: notes");
        fixture.write("a.rs", "one\n2\n");
        fixture.write("b.rs", "one\nmore\n");
        fixture.commit("fix(a): two");
        let found = changes(fixture.root(), None);
        let now = found[0].time;
        let mut merged = Merged::default();
        merged.add(fixture.root(), &found, now + FIX_WINDOW);
        assert_eq!((merged.changes, merged.settled, merged.repaired), (4, 2, 1));
        let mut early = Merged::default();
        early.add(fixture.root(), &found, now);
        assert_eq!((early.changes, early.settled, early.repaired), (4, 0, 0));
    }

    /// The commits of a topic branch are not merged yet.
    #[test]
    fn only_commits_of_the_default_branch_count() {
        let fixture = Fixture::new("stats_topic_branch");
        fixture.git_init();
        fixture.write(
            "harness/gates.toml",
            "version = 1\n[repo]\ndefault_branch = \"main\"\n",
        );
        fixture.write("a.rs", "one\n");
        fixture.commit("feat: a");
        fixture.git(&["branch", "-M", "main"]);
        fixture.git(&["switch", "--quiet", "-c", "feat/b"]);
        fixture.write("a.rs", "two\n");
        fixture.commit("fix: a");
        assert_eq!(changes(fixture.root(), None).len(), 1);
        // The remote branch is ahead of a local one that nobody updates.
        fixture.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert_eq!(changes(fixture.root(), None).len(), 2);
    }
}
