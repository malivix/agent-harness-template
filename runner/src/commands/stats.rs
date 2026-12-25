//! `harness stats [--since YYYY-MM-DD]`: five numbers on quality, attention, cost and speed, each
//! beside the period before. A report only: a number that decides a merge gets gamed.
//!
//! It reads Git history, the runner's own records and the session files of Claude Code. A rate
//! below [`MIN_N`] cases prints "not enough data".

mod sessions;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use super::Report;
use crate::checks::{duplicates::code::PATTERNS, test_integrity};
use crate::clock::utc_time;
use crate::config::project::Commits;
use crate::exit::{ExitCode, HarnessError};
use crate::trailers;
use sessions::Sessions;

/// The smallest sample a rate is printed for.
const MIN_N: usize = 10;

/// A fix in this time after a merge counts against the change that it repairs. Of the repairs in
/// 7 days here, 22 of 24 came in the first 3.
const FIX_WINDOW: u64 = 3 * DAY;

/// A fix that replaces fewer lines of a change rarely repairs it. The change must also have written
/// a quarter of all lines that the fix replaced: of 14 pairs below that here, 8 were unrelated.
const MIN_LINES: usize = 3;
const DAY: u64 = 24 * 60 * 60;

/// Claude Code deletes a session file that nobody used for this number of days.
const KEPT: u64 = 30;

/// The length of a period in days. Two of them fit into [`KEPT`].
const PERIOD: u64 = 14;

pub(super) const USAGE: &str = "usage: harness stats [--since <YYYY-MM-DD>]";

/// Runs the command.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let now = crate::clock::now();
    let usage = || HarnessError::Usage(USAGE.to_owned());
    let start = match args {
        [] => now - PERIOD * DAY,
        [flag, date] if flag == "--since" => day(date, now).ok_or_else(usage)?,
        _ => return Err(usage()),
    };
    let periods = Periods {
        starts: [start, start.saturating_sub(now - start)].map(utc_time),
        kept: utc_time(now - KEPT * DAY),
    };
    let root = super::ledger_cmd::here()?;
    let mut waits = [Vec::new(), Vec::new()];
    crate::ledger::visit_kind(&root, "run", |_, entry| {
        if let ("fast", Some(at), Some(ms)) = (&*entry.check, periods.of(&entry.ts), entry.wall_ms)
        {
            waits[at].push(ms);
        }
    });
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let mut merged = Merged::default();
    let sessions = std::thread::scope(|scope| {
        let sessions = scope.spawn(|| {
            let home = PathBuf::from(home?);
            Some(Sessions::read(&home, &root, &periods))
        });
        for repo in repos(&root) {
            merged.add(&repo, &periods, now);
        }
        sessions.join().ok().flatten().unwrap_or_default()
    });
    Ok(Report {
        lines: scorecard(&merged, &sessions, waits, &periods),
        code: ExitCode::Success,
    })
}

/// The start of the UTC day `date`, or `None` when it is no day up to `now`.
fn day(date: &str, now: u64) -> Option<u64> {
    let mut days = (0..=now / DAY).rev().map(|day| day * DAY);
    days.find(|start| utc_time(*start).split('T').next() == Some(date))
}

/// The period of the report, 0, and the one of the same length before it, 1.
#[derive(Debug)]
struct Periods {
    starts: [String; 2],
    /// Session files used since this time are not deleted yet.
    kept: String,
}

impl Periods {
    /// The period of an RFC 3339 time in UTC.
    fn of(&self, time: &str) -> Option<usize> {
        self.starts.iter().position(|start| time >= start.as_str())
    }
}

/// A value of the table, and the fraction that the trend compares.
type Cell = (String, Option<[u64; 2]>);

fn too_few(cases: usize) -> Cell {
    (format!("not enough data (n={cases})"), None)
}

/// A percentage.
fn share([part, whole]: [usize; 2]) -> Cell {
    if whole < MIN_N {
        return too_few(whole);
    }
    let text = format!("{} % (n={whole})", part * 100 / whole);
    (text, Some([part as u64, whole as u64]))
}

/// An average for each merged change.
fn average(count: u64, changes: usize) -> Cell {
    if changes < MIN_N {
        return too_few(changes);
    }
    let whole = changes as u64;
    let text = match count / whole {
        small @ 0..100 => format!("{small}.{} (n={changes})", count % whole * 10 / whole),
        large => format!("{large} (n={changes})"),
    };
    (text, Some([count, whole]))
}

/// The median and the slowest 5 %. The trend compares the median.
fn wait(mut waits: Vec<u64>) -> Cell {
    if waits.len() < MIN_N {
        return too_few(waits.len());
    }
    waits.sort_unstable();
    let [median, slow] = [50, 95].map(|percent| waits[(waits.len() - 1) * percent / 100]);
    let seconds = |ms: u64| format!("{}.{} s", ms / 1000, ms % 1000 / 100);
    let [middle, end] = [median, slow].map(seconds);
    let text = format!("{middle}, 5 % above {end} (n={})", waits.len());
    (text, Some([median, 1]))
}

/// Compares two averages. Less than 20 % is no difference.
fn by_fifth([a, n]: [u64; 2], [b, m]: [u64; 2]) -> Ordering {
    let [now, before] = [(a, m), (b, n)].map(|(x, y)| u128::from(x) * u128::from(y));
    if now.abs_diff(before) * 5 < before.max(1) {
        return Ordering::Equal;
    }
    now.cmp(&before)
}

/// Compares two shares. A difference below two standard errors is chance.
fn by_error([a, n]: [u64; 2], [b, m]: [u64; 2]) -> Ordering {
    let [a, n, b, m] = [a, n, b, m].map(u128::from);
    let (hits, all) = (a + b, n + m);
    if (a * m).abs_diff(b * n).pow(2) * all <= 4 * hits * (all - hits) * n * m {
        return Ordering::Equal;
    }
    (a * m).cmp(&(b * n))
}

/// The report lines.
fn scorecard(
    merged: &Merged,
    sessions: &Sessions,
    waits: [Vec<u64>; 2],
    periods: &Periods,
) -> Vec<String> {
    let used = |what: usize| {
        [0, 1].map(|at| match &sessions.oldest {
            None => ("not measured: no session files".to_owned(), None),
            Some(oldest) if *oldest > periods.starts[at] => {
                let first = oldest.split('T').next().unwrap_or_default();
                (format!("not measured: files from {first}"), None)
            }
            Some(_) => match sessions.counts(at)[what] {
                0 => ("not measured: none in the files".to_owned(), None),
                count => average(count, merged.all[at]),
            },
        })
    };
    let shares = |part: &[BTreeSet<_>; 2], whole: [usize; 2]| {
        [0, 1].map(|at| share([part[at].len(), whole[at]]))
    };
    let [start, before] = [0, 1].map(|at| periods.starts[at].split('T').next().unwrap_or_default());
    let mut lines = vec![format!(
        "{:<48} | {:<36} | {:<36} | trend",
        "number (lower is better)",
        format!("since {start}"),
        format!("{before} to {start}")
    )];
    for (name, [now, old], compare) in [
        (
            "1 code changes repaired within 3 days",
            shares(&merged.repaired, merged.settled),
            by_error as fn([u64; 2], [u64; 2]) -> Ordering,
        ),
        ("2 typed messages per merged change", used(0), by_fifth),
        ("3 output tokens per merged change", used(1), by_fifth),
        (
            "4 wait for `verify fast`, median",
            waits.map(wait),
            by_fifth,
        ),
        (
            "5 code changes that weaken a test, not disclosed",
            shares(&merged.weakened, merged.code),
            by_error,
        ),
    ] {
        let trend = match (now.1, old.1) {
            (Some(one), Some(two)) => match compare(one, two) {
                Ordering::Less => "better",
                Ordering::Equal => "same",
                Ordering::Greater => "worse",
            },
            _ => "too few",
        };
        lines.push(format!(
            "{name:<48} | {:<36} | {:<36} | {trend}",
            now.0, old.0
        ));
    }
    for (name, found) in [("1", &merged.repaired), ("5", &merged.weakened)] {
        let newest = found[0].iter().rev().take(5);
        let ids: Vec<&str> = newest.map(|(_, id)| id.get(..10).unwrap_or(id)).collect();
        if !ids.is_empty() {
            lines.push(format!("Read for {name}, newest first: {}", ids.join(", ")));
        }
    }
    if sessions.broken > 0 {
        lines.push(format!("Skipped {} broken session lines.", sessions.broken));
    }
    lines.push(
        "Estimates, no gate. 1 leaves out fixes. 2 and 3 count Claude Code only, in sessions \
         started in this checkout."
            .to_owned(),
    );
    lines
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
    /// The range of the branch commits, for a merge commit.
    branch: Option<String>,
    time: u64,
    /// The subject. For a merge commit, the title of the pull request in its body.
    title: String,
    message: String,
    /// The commits that the text names: `Fixes: 1a2b3c4`, `This reverts commit 1a2b3c4`.
    undone: Vec<String>,
    repair: bool,
    /// False for a change of Markdown files alone.
    code: bool,
    /// The number of lines that it replaced or removed, outside Markdown.
    replaced: usize,
    /// How many of them each older change wrote.
    wrote: BTreeMap<Rc<str>, usize>,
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

/// The changes that a later fix repaired in [`FIX_WINDOW`]. `changes` starts with the newest.
fn repaired(changes: &[Change]) -> BTreeSet<&str> {
    let mut found = BTreeSet::new();
    for (at, fix) in changes.iter().enumerate().filter(|(_, fix)| fix.repair) {
        let older = &changes[at + 1..];
        let mut ids: Vec<&str> = fix.names(older).iter().map(|old| &*old.id).collect();
        if ids.is_empty() {
            // A revert can be one line long. It undoes the change that wrote most of its lines.
            let least = match reverted(&fix.title) {
                Some(_) => fix.replaced.div_ceil(2),
                None => MIN_LINES.max(fix.replaced.div_ceil(4)),
            };
            let wrote = fix.wrote.iter().filter(|(_, count)| **count >= least);
            ids = wrote.map(|(id, _)| &**id).collect();
        }
        let in_time = |old: &&Change| fix.time <= old.time + FIX_WINDOW;
        let old = older.iter().filter(in_time).map(|old| old.id.as_str());
        found.extend(old.filter(|id| ids.contains(id)));
    }
    found
}

/// The merged changes of all repositories, for each period. A set holds times and commits.
#[derive(Debug, Default)]
struct Merged {
    all: [usize; 2],
    code: [usize; 2],
    /// The code changes that are older than [`FIX_WINDOW`]. A fix is none of them: a planned
    /// series of small fixes changes its own lines often.
    settled: [usize; 2],
    repaired: [BTreeSet<(u64, String)>; 2],
    weakened: [BTreeSet<(u64, String)>; 2],
}

impl Merged {
    fn add(&mut self, repo: &Path, periods: &Periods, now: u64) {
        let tip = tip(repo);
        let since = &periods.starts[1];
        let (changes, weakened) = std::thread::scope(|scope| {
            let weakened = scope.spawn(|| weakened(repo, &tip, since));
            (changes(repo, &tip, since), weakened.join())
        });
        let weakened = weakened.unwrap_or_default();
        let repaired = repaired(&changes);
        let project = crate::config::project::Project::load(repo).unwrap_or_default();
        for change in &changes {
            let Some(at) = periods.of(&utc_time(change.time)) else {
                continue;
            };
            self.all[at] += 1;
            let row = || (change.time, change.id.clone());
            self.code[at] += usize::from(change.code);
            if change.code && !change.repair && change.time + FIX_WINDOW <= now {
                self.settled[at] += 1;
                if repaired.contains(&*change.id) {
                    self.repaired[at].insert(row());
                }
            }
            if weakened.contains(&change.id) && !discloses(repo, change, &project.commits) {
                self.weakened[at].insert(row());
            }
        }
    }
}

/// The IDs of the merged changes that weaken a test, by the logic of `test-integrity`.
fn weakened(repo: &Path, tip: &str, since: &str) -> BTreeSet<String> {
    let whole = ["--no-renames", "--unified=2000000", "--format=%x00%x01%H"];
    let paths = [&["--"], PATTERNS].concat();
    let text = log(repo, &whole, tip, since, &paths);
    let changes: Vec<&str> = text.split("\0\u{1}").skip(1).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut found = Vec::new();
        while let Some(change) =
            changes.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
        {
            if let Some((id, diff)) = change.split_once('\n')
                && test_integrity::weakens(diff)
            {
                found.push(id.to_owned());
            }
        }
        found
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let parts = workers.into_iter().filter_map(|worker| worker.join().ok());
        parts.flatten().collect()
    })
}

/// True when the change explains its tests with a trailer that `commits` accepts. A squash puts
/// the messages of a branch in a row, so any line counts. A merge commit leaves them on the branch.
fn discloses(repo: &Path, change: &Change, rules: &Commits) -> bool {
    let range = change.branch.as_deref();
    let branch = range.map_or_default(|range| git(repo, &["log", "--format=%B", range]));
    let key = &rules.test_change_trailer;
    let lines = change.message.lines().chain(branch.lines());
    let values = lines.filter_map(|line| line.split_once(':'));
    let values = values.filter(|(name, _)| name.eq_ignore_ascii_case(key));
    // A trailer of more than one line stands only in the last paragraph.
    let folded = trailers::find(&change.message, key);
    let mut values = values
        .map(|(_, value)| value)
        .chain(folded.iter().map(String::as_str));
    values.any(|value| {
        trailers::meets_rules_with(value, rules.trailer_min_words, &rules.trailer_blocklist)
    })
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

/// The first-parent log of `tip` with a diff for each change.
fn log(repo: &Path, format: &[&str], tip: &str, since: &str, paths: &[&str]) -> String {
    let since = format!("--since={since}");
    let fixed = [
        "log",
        "--first-parent",
        "-m",
        "-p",
        "--root",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--inter-hunk-context=0",
        "--submodule=short",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        &since,
    ];
    git(repo, &[&fixed, format, &[tip], paths].concat())
}

/// The merged changes of `repo` since the time, newest first. None without Git.
fn changes(repo: &Path, tip: &str, since: &str) -> Vec<Change> {
    let format = "--format=%x00%x01%H %P%x09%ct%x09%s%n%b%x01";
    let text = log(repo, &["-M", "-U0", format], tip, since, &["--"]);
    let mut owners = Owners::default();
    // From the oldest on: each change takes over the lines that it writes.
    let commits = text.rsplit("\0\u{1}");
    let mut found: Vec<Change> = commits
        .filter_map(|commit| {
            let (message, diff) = commit.split_once('\u{1}')?;
            let mut change = change(message)?;
            owners.apply(&mut change, diff);
            Some(change)
        })
        .collect();
    found.reverse();
    found
}

/// The change that wrote each line of each file, as `git blame --first-parent` finds it, but for
/// all files in one pass: a process for each file of each fix took 14 s here. No entry is a change
/// before the log.
#[derive(Debug, Default)]
struct Owners(BTreeMap<String, Vec<Owner>>);

type Owner = Option<Rc<str>>;

impl Owners {
    /// Moves on by the diff of one change, without context lines.
    fn apply(&mut self, change: &mut Change, diff: &str) {
        let me: Owner = Some(Rc::from(change.id.as_str()));
        let mut lines = diff.split('\n');
        let mut file = Lines::default();
        while let Some(line) = lines.next() {
            if let Some(names) = line.strip_prefix("diff --git ") {
                file.close(&mut self.0);
                let end = Path::new(names.trim_end_matches('"'));
                file.text = end.extension() == Some("md".as_ref());
                change.code |= !file.text;
            } else if let Some(name) = line
                .strip_prefix("rename from ")
                .or_else(|| line.strip_prefix("--- a/"))
            {
                let name = name.trim_end_matches('\t');
                file.old = self.0.remove(name).unwrap_or(file.old);
            } else if let Some(name) = line
                .strip_prefix("rename to ")
                .or_else(|| line.strip_prefix("+++ b/"))
            {
                name.trim_end_matches('\t').clone_into(&mut file.name);
            } else if let Some([start, gone, added]) = hunk(line) {
                let owners = file.replace(start, gone, added, &me);
                if !file.text {
                    change.replaced += gone;
                    let mut count = |owner| *change.wrote.entry(owner).or_default() += 1;
                    owners.into_iter().flatten().for_each(&mut count);
                }
                // The text of the lines can look like a header. A note on a missing line break
                // starts with a backslash.
                let text = lines.by_ref().filter(|text| !text.starts_with('\\'));
                text.take(gone + added).for_each(drop);
            }
        }
        file.close(&mut self.0);
    }
}
/// The lines of one file while a diff changes them.
#[derive(Debug, Default)]
struct Lines {
    name: String,
    /// True for Markdown.
    text: bool,
    old: Vec<Owner>,
    new: Vec<Owner>,
    /// How many of the old lines are done.
    done: usize,
}

impl Lines {
    /// Replaces the old lines from number `start` on, and returns who wrote them.
    fn replace(&mut self, start: usize, gone: usize, added: usize, me: &Owner) -> Vec<Owner> {
        // Without old lines, `start` is the line before the new ones.
        let start = if gone == 0 {
            start
        } else {
            start.saturating_sub(1)
        };
        self.keep(start);
        self.done += gone;
        self.new.extend(std::iter::repeat_n(me.clone(), added));
        (start..start + gone)
            .map(|at| self.old.get(at).cloned().flatten())
            .collect()
    }

    fn keep(&mut self, end: usize) {
        let kept = (self.done..end).map(|at| self.old.get(at).cloned().flatten());
        self.new.extend(kept);
        self.done = self.done.max(end);
    }

    /// Stores the new lines under the new name. A deleted file has none.
    fn close(&mut self, files: &mut BTreeMap<String, Vec<Owner>>) {
        self.keep(self.old.len());
        let done = std::mem::take(self);
        if !done.name.is_empty() {
            files.insert(done.name, done.new);
        }
    }
}

/// The first old line, the number of old lines and the number of new lines of a hunk header, such
/// as `@@ -12,3 +12,4 @@`.
fn hunk(line: &str) -> Option<[usize; 3]> {
    let (old, new) = line.strip_prefix("@@ -")?.split_once(" +")?;
    let count = |range: &str| match range.split_once(',') {
        Some((_, count)) => count.parse().ok(),
        None => Some(1),
    };
    let start = old.split(',').next()?.parse().ok()?;
    Some([start, count(old)?, count(new.split(' ').next()?)?])
}

/// Reads one commit of the log. A merge commit has the title of the pull request in its body, or
/// only the name of the branch, such as `Merge branch 'fix/total'`.
fn change(message: &str) -> Option<Change> {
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
    let is_merge = ids.next().is_some();
    let has_branch = subject.starts_with("Merged in ")
        || (is_merge && generated.iter().any(|start| subject.starts_with(start)));
    let commit = |after: &str| {
        let named = after.split(|end: char| !end.is_ascii_hexdigit()).next()?;
        (named.len() >= 7).then(|| named.to_owned())
    };
    let fixes = message
        .lines()
        .filter_map(|line| line.strip_prefix("Fixes: "));
    let mut undone: Vec<String> = fixes.filter_map(commit).collect();
    let has_fixes = !undone.is_empty();
    undone.extend(
        message
            .split("This reverts commit ")
            .skip(1)
            .filter_map(commit),
    );
    let title = lines.next().filter(|_| has_branch).unwrap_or(subject);
    let kind = title.split(|end: char| !end.is_ascii_alphabetic()).next();
    // `fix/total`, and with the owner of a fork `someone/fix/total`.
    let branch = |name: &str| name.split('/').rev().skip(1).any(is_fix);
    let repair = kind.is_some_and(is_fix)
        || reverted(title).is_some()
        || has_fixes
        || (has_branch && !title.contains(": ") && subject.split([' ', '\'']).any(branch));
    Some(Change {
        id: id.to_owned(),
        branch: is_merge.then(|| format!("{parent}..{id}")),
        time: time.parse().ok()?,
        title: title.to_owned(),
        message: message.to_owned(),
        undone,
        repair,
        code: false,
        replaced: 0,
        wrote: BTreeMap::new(),
    })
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

    fn periods(starts: [&str; 2]) -> Periods {
        Periods {
            starts: starts.map(str::to_owned),
            kept: String::new(),
        }
    }

    /// The merged changes of `fixture`, newest first.
    fn history(fixture: &Fixture) -> Vec<Change> {
        changes(fixture.root(), &tip(fixture.root()), "2020-01-01")
    }

    #[test]
    fn small_samples_say_not_enough_data() {
        assert_eq!(share([1, 9]), too_few(9));
        assert_eq!(average(90, 9), too_few(9));
        assert_eq!(wait(vec![9; 9]).0, "not enough data (n=9)");
    }

    #[test]
    fn a_value_shows_its_sample() {
        assert_eq!(share([2, 20]).0, "10 % (n=20)");
        assert_eq!(average(25, 10).0, "2.5 (n=10)");
        assert_eq!(average(12_345, 10).0, "1234 (n=10)");
        let waits = (1..=20).rev().map(|n| n * 1000).collect();
        assert_eq!(wait(waits).0, "10.0 s, 5 % above 19.0 s (n=20)");
    }

    /// A small difference is chance, and no reason to act.
    #[test]
    fn a_trend_needs_a_clear_difference() {
        assert_eq!(by_fifth([119, 10], [100, 10]), Ordering::Equal);
        assert_eq!(by_fifth([120, 10], [100, 10]), Ordering::Greater);
        assert_eq!(by_fifth([100, 20], [100, 10]), Ordering::Less);
        assert_eq!(by_fifth([0, 1], [0, 1]), Ordering::Equal);
        assert_eq!(by_error([20, 100], [10, 100]), Ordering::Equal);
        assert_eq!(by_error([30, 100], [10, 100]), Ordering::Greater);
        assert_eq!(by_error([10, 100], [30, 100]), Ordering::Less);
        assert_eq!(by_error([0, 10], [0, 10]), Ordering::Equal);
    }

    #[test]
    fn a_date_is_a_day_up_to_now() {
        let now = 1_767_225_600 + 5;
        assert_eq!(day("2026-01-01", now), Some(1_767_225_600));
        for wrong in ["2026-01-02", "2026-1-1", "2025-02-29", "x"] {
            assert_eq!(day(wrong, now), None, "{wrong}");
        }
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
        let found = history(&fixture);
        assert_eq!(repaired(&found), BTreeSet::from([&*first, &*fix]));
        let now = found[0].time;
        let mut merged = Merged::default();
        let periods = periods(["2025-12-31", "2025-12-30"]);
        merged.add(fixture.root(), &periods, now + FIX_WINDOW);
        // A fix is no change that needs a repair, and text is no code.
        assert_eq!((merged.all, merged.code), ([5, 0], [4, 0]));
        assert_eq!(merged.settled, [2, 0]);
        assert_eq!(merged.repaired[0], BTreeSet::from([(now, first)]));
        let mut early = Merged::default();
        early.add(fixture.root(), &periods, now);
        assert_eq!(early.settled, [0, 0]);
    }

    /// A large fix touches lines of many changes that it does not repair.
    #[test]
    fn a_repaired_change_wrote_a_quarter_of_the_replaced_lines() {
        let fixture = Fixture::new("stats_quarter");
        fixture.git_init();
        let lines = |from: usize, to: usize| -> String {
            (from..to).map(|n| n.to_string() + "\n").collect()
        };
        fixture.write("a.rs", &lines(0, 10));
        let most = fixture.commit("feat: a");
        fixture.write("b.rs", &lines(0, 3));
        let few = fixture.commit("feat: b");
        fixture.write("a.rs", "");
        fixture.write("b.rs", "");
        fixture.commit("fix: all");
        assert_eq!(repaired(&history(&fixture)), BTreeSet::from([&*most]));
        fixture.git(&["reset", "--quiet", "--hard", "HEAD~1"]);
        fixture.write("a.rs", "");
        fixture.write("b.rs", "");
        fixture.commit(&format!("feat: all\n\nFixes: {}\n", &few[..12]));
        assert_eq!(repaired(&history(&fixture)), BTreeSet::from([&*few]));
    }

    /// The own trace of the lines must agree with `git blame`.
    #[test]
    fn the_trace_of_the_lines_agrees_with_git_blame() {
        let fixture = Fixture::new("stats_blame");
        fixture.git_init();
        for (name, text) in [
            ("a file.rs", "1\n2\n3\n4\n5\n6\n7\n8"),
            ("a file.rs", "0\n1\n2\n4\n5\nfive\n6\n-- a/x\n8\n"),
            ("a file.rs", "1\n2\n4\nfour\n5\n6\n@@ -1 +1 @@\n8\n9"),
        ] {
            fixture.write(name, text);
            fixture.commit("feat: next");
        }
        fixture.git(&["mv", "a file.rs", "b.rs"]);
        fixture.commit("refactor: move");
        fixture.write("b.rs", "");
        fixture.commit("fix: all");
        let args = ["blame", "-l", "-s", "--root", "HEAD~1", "--", "b.rs"];
        let mut wanted: BTreeMap<String, usize> = BTreeMap::new();
        for line in git(fixture.root(), &args).lines() {
            let id = line.split(' ').next().unwrap();
            *wanted.entry(id.to_owned()).or_default() += 1;
        }
        let found = history(&fixture);
        let wrote = found[0].wrote.iter();
        let wrote: BTreeMap<String, usize> = wrote.map(|(id, n)| (id.to_string(), *n)).collect();
        assert_eq!((wrote, found[0].replaced), (wanted, 9));
    }

    /// Only a trailer with a reason explains a weaker test, also in the middle of a squash.
    #[test]
    fn a_weaker_test_without_a_trailer_counts() {
        let fixture = Fixture::new("stats_weaker");
        fixture.git_init();
        let test =
            |value: usize| format!("#[test]\nfn a() {{\n    assert_eq!(f(), {value});\n}}\n");
        let why = "Test-change: the new rule gives another value for the same old input";
        fixture.write("tests/a.rs", &test(1));
        fixture.commit("feat: a");
        fixture.write("tests/a.rs", &test(2));
        let silent = fixture.commit("feat: b");
        fixture.write("tests/a.rs", &test(3));
        fixture.commit(&format!("feat: c\n\n* one\n\n{why}\n\n* two\n"));
        fixture.git(&["switch", "--quiet", "-c", "topic"]);
        fixture.write("tests/a.rs", &test(4));
        fixture.commit(&format!("feat: d\n\n{why}\n"));
        fixture.git(&["switch", "--quiet", "-"]);
        fixture.git(&["merge", "--quiet", "--no-ff", "-m", "Merge topic", "topic"]);
        let mut merged = Merged::default();
        merged.add(fixture.root(), &periods(["2025-12-31", "2025-12-30"]), 0);
        let ids: Vec<&String> = merged.weakened[0].iter().map(|(_, id)| id).collect();
        assert_eq!(ids, [&silent]);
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
            let found = change(&format!("a b c\t1\t{message}")).unwrap();
            assert_eq!(
                (found.repair, reverted(&found.title)),
                (repair, reverts),
                "{message}"
            );
        }
    }

    /// The changes that the merged changes of `fixture` repaired, without fixes.
    fn repaired_changes(fixture: &Fixture) -> BTreeSet<String> {
        let found = history(fixture);
        let ids = repaired(&found);
        let changes = found.iter().filter(|change| !change.repair);
        let ids = changes.filter(|change| ids.contains(&*change.id));
        ids.map(|change| change.id.clone()).collect()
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
            let found = repaired_changes(&fixture);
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
        assert_eq!(repaired_changes(&fixture), BTreeSet::from([line.clone()]));
        fixture.write("a.rs", "one\n2\n3\n4\n5\n");
        let search = fixture.commit("feat: search");
        fixture.write("a.rs", "one\n2\nthree\n4\n5\n");
        fixture.commit("refactor: names");
        fixture.write("a.rs", "one\n");
        fixture.commit("revert(a): drop the search");
        let found = repaired_changes(&fixture);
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
        assert_eq!(history(&fixture).len(), 1);
        // The remote branch is ahead of a local one that nobody updates.
        fixture.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert_eq!(history(&fixture).len(), 2);
    }
}
