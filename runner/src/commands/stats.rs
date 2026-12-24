//! `harness stats [--since YYYY-MM-DD]`: quality and speed, from local Git history and the
//! runner's own records. A report only: a number that decides a merge gets gamed.
//!
//! Read the two together: a shorter wait can come from a check that is gone. A rate below
//! [`MIN_N`] cases prints "not enough data".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::ledger::Line;

/// The smallest sample a rate is printed for.
const MIN_N: usize = 10;

/// A fix in this time after a merge counts against the change that it repairs. Of the repairs in
/// 7 days here, 22 of 24 came in the first 3.
const FIX_WINDOW: u64 = 3 * DAY;

/// A fix that replaces fewer lines of a change rarely repairs it.
const MIN_LINES: usize = 3;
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
        .filter(|line| line.kind == "run")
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
    let [changes, fixes] = [&merged.changes, &merged.fixes];
    let mut repaired = format!(
        "code changes repaired within 3 days of the merge: {}",
        share(changes.repaired.len(), changes.settled)
    );
    if !changes.repaired.is_empty() {
        let newest = changes.repaired.iter().rev().take(5);
        let ids: Vec<&str> = newest
            .map(|(_, id)| id.get(..10).unwrap_or(id.as_str()))
            .collect();
        repaired.push_str("; newest: ");
        repaired.push_str(&ids.join(", "));
    }
    vec![
        repaired,
        format!(
            "fixes that another fix changed within 3 days: {} of {}",
            fixes.repaired.len(),
            fixes.settled
        ),
        format!("wait for `verify fast`, with reused and skipped steps: {wait}"),
        "Estimates: a planned series of changes counts too. A fix that only adds lines, or \
         replaces one or two, does not. Not measured: the owner's time and CI results."
            .to_owned(),
    ]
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
    /// The subject. For a merge commit, the title of the pull request in its body.
    title: String,
    /// The commits that the text names: `This reverts commit 1a2b3c`.
    undone: Vec<String>,
    repair: bool,
    /// The files that are not Markdown. A change of text alone has none.
    code: Vec<String>,
}

impl Change {
    /// Those of the `older` changes that this repair names: by their commits, else one by its
    /// title. Two changes can have the same title, so a title with its number comes first.
    fn names<'a>(&self, older: &'a [Self]) -> Vec<&'a Self> {
        let is_named = |old: &&Self| self.undone.iter().any(|id| old.id.starts_with(id));
        let named: Vec<&Self> = older.iter().filter(is_named).collect();
        if !named.is_empty() {
            return named;
        }
        let Some(title) = reverted(&self.title) else {
            return Vec::new();
        };
        let same = older.iter().find(|old| old.title == title);
        same.or_else(|| older.iter().find(|old| is_same(title, &old.title)))
            .into_iter()
            .collect()
    }
}

/// What a revert undoes: `Revert "feat: a" (#2)`, `revert: feat: a`, `revert(api): a`.
fn reverted(title: &str) -> Option<&str> {
    if let Some(quoted) = title.strip_prefix("Revert \"") {
        return quoted.rsplit_once('"').map(|(inner, _)| inner);
    }
    let (kind, text) = title.split_once(": ")?;
    let kind = kind.split(['(', '!']).next()?;
    kind.eq_ignore_ascii_case("revert").then_some(text)
}

/// True for `feat: a` and `feat: a (#2)`, but not for two titles with different numbers.
fn is_same(one: &str, two: &str) -> bool {
    let split = |title: &str| {
        let (text, number) = title.strip_suffix(')')?.rsplit_once(" (#")?;
        Some((text.to_owned(), number.parse::<u64>().ok()?))
    };
    match (split(one), split(two)) {
        (Some(one), Some(two)) => one == two,
        (Some((text, _)), None) => text == two,
        (None, Some((text, _))) => text == one,
        (None, None) => one == two,
    }
}

/// One kind of merged code changes that are older than [`FIX_WINDOW`].
#[derive(Debug, Default)]
struct Group {
    settled: usize,
    /// Time and commit of those that a fix repaired in that time, oldest first.
    repaired: BTreeSet<(u64, String)>,
}

/// The merged code changes of all repositories. Fixes stand apart: a planned series of small
/// fixes changes its own lines often.
#[derive(Debug, Default)]
struct Merged {
    changes: Group,
    fixes: Group,
}

impl Merged {
    fn add(&mut self, repo: &Path, changes: &[Change], now: u64) {
        let settled: BTreeMap<&str, &Change> = changes
            .iter()
            .filter(|change| !change.code.is_empty() && change.time + FIX_WINDOW <= now)
            .map(|change| (change.id.as_str(), change))
            .collect();
        for change in settled.values() {
            self.group(change).settled += 1;
        }
        for (at, repair) in changes.iter().enumerate() {
            if !repair.repair {
                continue;
            }
            let named = repair.names(&changes[at + 1..]);
            let ids = if named.is_empty() {
                blamed(repo, repair)
            } else {
                let ids = named.iter().map(|change| change.id.clone());
                ids.map(|id| (id, MIN_LINES)).collect()
            };
            // A revert can be one line long. It undoes the change that wrote most of its lines.
            let enough = match reverted(&repair.title) {
                Some(_) if named.is_empty() => ids.values().sum::<usize>().div_ceil(2),
                _ => MIN_LINES,
            };
            for (id, count) in ids {
                if let Some(change) = settled.get(id.as_str())
                    && count >= enough
                    && repair.time <= change.time + FIX_WINDOW
                {
                    let row = (change.time, change.id.clone());
                    self.group(change).repaired.insert(row);
                }
            }
        }
    }

    const fn group(&mut self, change: &Change) -> &mut Group {
        if change.repair {
            &mut self.fixes
        } else {
            &mut self.changes
        }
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
        "--format=%x00%H %P%x09%ct%x09%s%n%b%x01",
    ];
    args.extend(since.as_deref());
    args.push(&tip);
    git(repo, &args).split('\0').filter_map(change).collect()
}

/// Reads one commit of the log. A merge commit has the title of the pull request in its body, or
/// only the name of the branch, such as `Merge branch 'fix/total'`.
fn change(text: &str) -> Option<Change> {
    let (message, files) = text.split_once('\u{1}')?;
    let mut lines = message.lines().filter(|line| !line.trim().is_empty());
    let mut head = lines.next()?.splitn(3, '\t');
    let (mut ids, time, subject) = (head.next()?.split(' '), head.next()?, head.next()?);
    let is_fix = |word: &str| {
        let words = ["fix", "fixes", "bugfix", "hotfix"];
        words.iter().any(|known| word.eq_ignore_ascii_case(known))
    };
    let (id, parent) = (ids.next()?, ids.next().unwrap_or_default());
    // A subject that Git, GitHub, GitLab or Bitbucket wrote. A merge can also have its own title.
    let generated = [
        "Merge pull request #",
        "Merge branch",
        "Merge remote-tracking",
    ];
    let is_merge = subject.starts_with("Merged in ")
        || (ids.next().is_some() && generated.iter().any(|start| subject.starts_with(start)));
    let undone = message
        .split("This reverts commit ")
        .skip(1)
        .filter_map(|after| after.split(|end: char| !end.is_ascii_hexdigit()).next())
        .filter(|commit| commit.len() >= 7);
    let title = lines.next().filter(|_| is_merge).unwrap_or(subject);
    let kind = title.split(|end: char| !end.is_ascii_alphabetic()).next();
    // `fix/total`, and with the owner of a fork `someone/fix/total`.
    let branch = |name: &str| name.split('/').rev().skip(1).any(is_fix);
    let repair = kind.is_some_and(is_fix)
        || reverted(title).is_some()
        || (is_merge && !title.contains(": ") && subject.split([' ', '\'']).any(branch));
    Some(Change {
        id: id.to_owned(),
        parent: parent.to_owned(),
        time: time.parse().ok()?,
        title: title.to_owned(),
        undone: undone.map(str::to_owned).collect(),
        repair,
        code: files
            .lines()
            .filter(|file| !file.is_empty() && Path::new(file).extension() != Some("md".as_ref()))
            .map(str::to_owned)
            .collect(),
    })
}

/// The changes that wrote the lines that `repair` replaced or removed, with their number of lines.
fn blamed(repo: &Path, repair: &Change) -> BTreeMap<String, usize> {
    let mut ids = BTreeMap::new();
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
        // An older line counts against no change, so Git need not look for its origin.
        let since = format!("--since={}", repair.time.saturating_sub(FIX_WINDOW));
        let mut args = vec!["blame", "--first-parent", "--root", "-l", "-s", &since];
        args.extend(ranges.iter().map(String::as_str));
        args.extend([repair.parent.as_str(), "--", file]);
        for line in git(repo, &args).lines() {
            if let Some(id) = line.split(' ').next() {
                *ids.entry(id.to_owned()).or_default() += 1;
            }
        }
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
    use crate::ledger::{Class, Entry};

    fn line(check: &str, wall_ms: Option<u64>) -> Line {
        let mut entry = Entry::new("run", check, Class::Run, 1_795_000_000);
        entry.wall_ms = wall_ms;
        Line {
            kind: "run".to_owned(),
            number: 1,
            entry,
        }
    }

    #[test]
    fn small_samples_say_not_enough_data() {
        let report = measures(&[line("fast", Some(9000))], &Merged::default());
        assert_eq!(
            report[..3],
            [
                "code changes repaired within 3 days of the merge: not enough data (n=0, need 10)",
                "fixes that another fix changed within 3 days: 0 of 0",
                "wait for `verify fast`, with reused and skipped steps: not enough data (n=1, need 10)",
            ]
        );
    }

    #[test]
    fn the_report_gives_repairs_and_waits() {
        let mut lines: Vec<Line> = (1..=20).map(|n| line("fast", Some(n * 1000))).collect();
        // A run of some steps has no time. The full tier is another wait.
        lines.push(line("fast", None));
        lines.push(line("full", Some(900_000)));
        let group = |settled, ids: &[&str]| Group {
            settled,
            repaired: (0..).zip(ids.iter().map(|id| (*id).to_owned())).collect(),
        };
        let merged = Merged {
            changes: group(20, &["0123456789abcdef", "b"]),
            fixes: group(9, &["c"]),
        };
        assert_eq!(
            measures(&lines, &merged)[..3],
            [
                "code changes repaired within 3 days of the merge: 10 % (n=20); newest: b, \
                 0123456789",
                "fixes that another fix changed within 3 days: 1 of 9",
                "wait for `verify fast`, with reused and skipped steps: median 10 s, slowest 5 % \
                 above 19 s (n=20)",
            ]
        );
    }

    /// A squash subject with no pull request number is a merged change too. Only a repair of three
    /// of the change's own lines counts, not one that adds lines to the same file.
    #[test]
    fn a_repair_counts_against_the_change_that_wrote_its_lines() {
        let fixture = Fixture::new("stats_repairs");
        fixture.git_init();
        fixture.write("a.rs", "one\ntwo\nthree\nfour\n");
        let first = fixture.commit("feat: a");
        fixture.write("b.rs", "one\ntwo\nthree\n");
        fixture.commit("feat: b (#2)");
        fixture.write("notes.md", "text\n");
        fixture.commit("docs: notes");
        fixture.write("a.rs", "one\n2\n3\n4\n");
        fixture.write("b.rs", "one\n2\n3\nmore\n");
        let fix = fixture.commit("fix(a): two");
        fixture.write("a.rs", "one\nii\niii\niv\n");
        fixture.commit("fix(a): roman");
        let found = changes(fixture.root(), None);
        let now = found[0].time;
        let mut merged = Merged::default();
        merged.add(fixture.root(), &found, now + FIX_WINDOW);
        let ids = |group: &Group| {
            let rows = group.repaired.iter().map(|(_, id)| id.clone());
            (group.settled, rows.collect::<Vec<_>>())
        };
        assert_eq!(ids(&merged.changes), (2, vec![first]));
        assert_eq!(ids(&merged.fixes), (2, vec![fix]));
        let mut early = Merged::default();
        early.add(fixture.root(), &found, now);
        assert_eq!((early.changes.settled, early.fixes.settled), (0, 0));
    }

    /// A project names its fixes in other ways, and GitHub puts the title of a pull request into
    /// the body of the merge commit.
    #[test]
    fn the_title_says_what_repairs() {
        for (message, repair, reverts) in [
            ("fix(a): x\n\nfeat: no\n", true, None),
            ("Fix the thing\n", true, None),
            (
                "Revert \"feat: a\"\n\nThis reverts b.\n",
                true,
                Some("feat: a"),
            ),
            ("Revert \"feat: a\" (#3)\n", true, Some("feat: a")),
            ("revert(api): feat: a\n", true, Some("feat: a")),
            ("revert: feat: a\n", true, Some("feat: a")),
            ("Revert button in the editor\n", false, None),
            ("Merge the two parsers (#7)\n\nFixes #7\n", false, None),
            // GitHub can also give a merge the title of the pull request.
            ("fix: thing (#7)\n\nWhat it does\n", true, None),
            ("feat: next (#7)\n\nFixes #7\n", false, None),
            (
                "Revert \"feat: a\" (#9)\n\nReverts o/x#7\n",
                true,
                Some("feat: a"),
            ),
            ("Merge pull request #2 from o/x\n\nfix: y\n", true, None),
            (
                "Merge pull request #2 from o/fix/x\n\nfeat: y\n",
                false,
                None,
            ),
            ("Merge pull request #2 from o/fix/x\n", true, None),
            (
                "Merge branch 'fix/x' into 'main'\n\nTotal is right\n",
                true,
                None,
            ),
            (
                "Merged in fix/x (pull request #3)\n\nTotal is right\n",
                true,
                None,
            ),
            ("Merge branch 'fix/x'\n", true, None),
            ("Merge branch 'feat/fix'\n", false, None),
            ("Fixed header for the table\n", false, None),
            ("fixture: z\n", false, None),
            ("feat: fix\n", false, None),
        ] {
            let found = change(&format!("a b c\t1\t{message}\u{1}\na b.rs\n")).unwrap();
            assert_eq!(
                (found.repair, reverted(&found.title)),
                (repair, reverts),
                "{message}"
            );
            assert_eq!(found.code, ["a b.rs"]);
        }
    }

    /// The changes that the merged changes of `fixture` repaired.
    fn repaired(fixture: &Fixture) -> Vec<String> {
        let found = changes(fixture.root(), None);
        let mut merged = Merged::default();
        merged.add(fixture.root(), &found, found[0].time + FIX_WINDOW);
        let rows = merged.changes.repaired.into_iter();
        rows.map(|(_, id)| id).collect()
    }

    /// A revert counts for the change that it names, in each form, also when it only adds lines.
    #[test]
    fn a_revert_counts_for_the_change_it_names() {
        let fixture = Fixture::new("stats_revert");
        fixture.git_init();
        fixture.write("a.rs", "one\ntwo\nthree\nfour\n");
        fixture.commit("feat: a");
        fixture.write("a.rs", "one\n");
        let less = fixture.commit("feat: b (#1)");
        fixture.write("a.rs", "one\n\n");
        let same = fixture.commit("feat: b (#5)");
        fixture.write("a.rs", "one\n\n\n");
        fixture.commit("feat: b and more");
        let both = BTreeSet::from([less.clone(), same.clone()]);
        let one = |id: &String| BTreeSet::from([id.clone()]);
        for (title, wanted) in [
            // The newest of two changes with one title, unless the number says which.
            ("Revert \"feat: b\" (#6)".to_owned(), one(&same)),
            ("revert: feat: b".to_owned(), one(&same)),
            ("Revert \"feat: b (#1)\" (#6)".to_owned(), one(&less)),
            ("revert(a): feat: b (#1)".to_owned(), one(&less)),
            (
                format!("Revert \"feat: b\"\n\nThis reverts commit {less}."),
                one(&less),
            ),
            (
                format!(
                    "revert(a): drop it\n\nThis reverts commit {less}.\n\
                     This reverts commit {same}."
                ),
                both,
            ),
        ] {
            fixture.write("a.rs", "one\ntwo\nthree\nfour\n");
            fixture.commit(&title);
            let found: BTreeSet<String> = repaired(&fixture).into_iter().collect();
            assert_eq!(found, wanted, "{title}");
            fixture.git(&["reset", "--quiet", "--hard", "HEAD~1"]);
        }
    }

    /// Without a commit and a title, a revert undoes the change that wrote most of its lines.
    #[test]
    fn a_revert_without_a_name_counts_by_its_lines() {
        let fixture = Fixture::new("stats_revert_lines");
        fixture.git_init();
        fixture.write("a.rs", "one\n");
        fixture.commit("feat: a");
        fixture.write("a.rs", "one\n2\n");
        let line = fixture.commit("feat: b");
        fixture.write("a.rs", "one\n");
        fixture.commit("revert(a): the number");
        assert_eq!(repaired(&fixture), [line.as_str()]);
        fixture.write("a.rs", "one\n2\n3\n4\n5\n");
        let search = fixture.commit("feat: search");
        fixture.write("a.rs", "one\n2\nthree\n4\n5\n");
        fixture.commit("refactor: names");
        fixture.write("a.rs", "one\n");
        fixture.commit("revert(a): drop the search");
        let found: BTreeSet<String> = repaired(&fixture).into_iter().collect();
        assert_eq!(found, BTreeSet::from([line, search]));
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
