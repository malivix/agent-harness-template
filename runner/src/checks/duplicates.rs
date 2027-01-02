//! `duplicates` (QM-22): a block of code in the added lines of the change that the project
//! holds a second time.
//!
//! The change is the merge base against the working tree, new files included. Before the first
//! commit of a branch, that base is `HEAD`. The check compares function bodies only, as tokens
//! (`code.rs`), so new names, comments and line breaks do not hide a copy. It leaves out test
//! and generated files. The limits are `[duplicates]` of `harness/project.toml`. The rules that
//! keep other text out are:
//!
//! - A block that moved, or that had both copies at the merge base, is not new. So a block
//!   counts only when the changed files hold more copies of it than at the merge base.
//! - Two blocks of the same form that share few names do different work (`SAME_NAMES`).
//! - A block that repeats one short form, such as match arms, is a table (`VARIETY`).
//!
//! `examined` is the count of changed files that the check compares. A changed file that is too long
//! or cannot be read is unread. One that the change does not touch is only named: the default
//! branch has it too, and nobody can repair it in this change. R-385 holds the numbers
//! behind each rule.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::ErrorKind;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::checks::{CheckContext, CheckOutput};
use crate::config::project::Duplicates;
use crate::engine::answer::{Gap, Reason};
use crate::exit::HarnessError;
use crate::record::Finding;
use crate::{git, trailers, walk};

pub(crate) mod code;
use code::{Language, Token};

pub(super) const QM: &str = "QM-22";

/// The trailer that accepts a copy: `Duplicate-code: <file> <why>`.
const TRAILER: &str = "Duplicate-code";

/// The lowest share, in percent, of names and values that both copies write the same.
const SAME_NAMES: usize = 70;

/// The lowest share, in percent, of tokens that start a form not seen before in the block. A
/// long block needs no more such forms than one of twice the token limit.
const VARIETY: usize = 50;

/// How many tokens one form has.
const FORM: usize = 6;

/// How many copies of one block are compared with each other. The limit keeps a file of a
/// thousand equal blocks fast.
const COPIES: usize = 8;

/// How many old lines between two added lines belong to the added block. Git keeps a line that
/// both versions share, such as `}`, when a copy replaces other code.
const GAP: usize = 3;

/// Names of a file or folder whose code is a test.
const TESTS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "testdata",
    "conftest",
    "fixtures",
];

/// Names of a folder whose code is a test, an example or another project's.
const FOLDERS: &[&str] = &[
    "spec",
    "e2e",
    "bench",
    "benches",
    "examples",
    "vendor",
    "third_party",
    "node_modules",
];

/// Runs the check.
///
/// # Errors
///
/// Returns the error of git.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let limits = &ctx.policy.duplicates;
    let changed: BTreeSet<&PathBuf> = ctx
        .changed_files
        .iter()
        .filter(|path| is_compared(path, limits))
        .collect();
    if changed.is_empty() {
        return Ok(CheckOutput {
            skipped: Some("no compared code changed".to_owned()),
            ..CheckOutput::default()
        });
    }
    // Without a merge base the planner runs this check only when `HEAD` is that commit.
    let base = ctx.merge_base.unwrap_or("HEAD");
    let tracked = git::tracked_files(ctx.root)?;
    let (files, unread) = changed_files(ctx.root, base, (&changed, &tracked), limits)?;
    let mut output = CheckOutput {
        examined: changed.len().saturating_sub(unread.len()) as u64,
        expected: Some(changed.len() as u64),
        unread,
        ..CheckOutput::default()
    };
    let seeds = seeds(&files, limits.min_tokens);
    if seeds.is_empty() {
        return Ok(output);
    }
    let (all, others) = with_other_files(ctx.root, files, (&seeds, &tracked), limits);
    output.note = not_compared(&others);
    let copies = copies(&all, &seeds, limits);
    if copies.is_empty() {
        return Ok(output);
    }
    let accepted = accepted(ctx, base)?;
    let (dropped, kept): (Vec<Copy>, Vec<Copy>) = copies.into_iter().partition(|copy| {
        let path = walk::path_text(&all[copy.new.file].path);
        let names = |value: &String| {
            value
                .strip_prefix(&path)
                .is_some_and(|why| why.starts_with(' '))
        };
        accepted.iter().any(names)
    });
    output.findings = kept.iter().map(|copy| copy.finding(&all, limits)).collect();
    let excused = (!dropped.is_empty())
        .then(|| format!("{} accepted by a {TRAILER}: trailer", dropped.len()));
    let notes: Vec<String> = excused.into_iter().chain(output.note.take()).collect();
    output.note = (!notes.is_empty()).then(|| notes.join(", "));
    Ok(output)
}

/// How many files the note names.
const NAMED: usize = 3;

/// Names the files that can hold the first copy of a block and were not read.
fn not_compared(others: &[Gap]) -> Option<String> {
    let name = |gap: &Gap| format!("{} ({})", walk::path_text(&gap.path), gap.reason);
    let names: Vec<String> = others.iter().take(NAMED).map(name).collect();
    let more = match others.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    (!names.is_empty()).then(|| format!("not compared with {}{more}", names.join(", ")))
}

/// True for a source file that is no test, by its name and the names of its folders.
pub(super) fn is_compared(path: &Path, limits: &Duplicates) -> bool {
    let Some(language) = Language::of(path) else {
        return false;
    };
    let text = walk::path_text(path);
    let is_test = |part: &str| {
        let stem = part.split_once('.').map_or(part, |(stem, _)| stem);
        TESTS.contains(&stem)
            || stem.ends_with("_test")
            || stem.ends_with("_tests")
            || (language == Language::Python && stem.starts_with("test_"))
            || part.contains(".test.")
            || part.contains(".spec.")
            || part.contains(".min.")
            || part.contains(".Tests")
    };
    let folders = text.rsplit_once('/').map_or("", |(folders, _)| folders);
    !text.split('/').any(is_test)
        && !folders.split('/').any(|part| FOLDERS.contains(&part))
        && !limits
            .skip
            .iter()
            .any(|glob| walk::glob_matches(glob, &text))
}

/// One source file.
#[derive(Default)]
struct File {
    path: PathBuf,
    tokens: Vec<Token>,
    /// The tokens at the merge base, for a file that the change touches.
    base: Vec<Token>,
    /// For each token, how many tokens from it on stand in added lines. Empty for old code.
    added: Vec<usize>,
    /// The same, with the gaps of [`GAP`] lines or fewer counted as added.
    filled: Vec<usize>,
}

impl File {
    fn new(path: &Path, text: &[u8]) -> Self {
        let language = Language::of(path);
        Self {
            path: path.to_path_buf(),
            tokens: language.map_or_else(Vec::new, |language| code::tokens(language, text)),
            ..Self::default()
        }
    }

    /// Sets which lines the change adds. The first line is at 0.
    fn set_added(&mut self, mut is_added: Vec<bool>) {
        self.added = runs(&self.tokens, &is_added);
        let mut last = None;
        for at in 0..is_added.len() {
            if is_added[at] {
                if let Some(last) = last.filter(|last| at - last <= GAP + 1) {
                    is_added[last..at].fill(true);
                }
                last = Some(at);
            }
        }
        self.filled = runs(&self.tokens, &is_added);
    }
}

/// For each token, how many tokens from it on stand in lines that `is_added` marks.
fn runs(tokens: &[Token], is_added: &[bool]) -> Vec<usize> {
    let mut runs = vec![0; tokens.len()];
    let mut run = 0;
    for (count, token) in runs.iter_mut().zip(tokens).rev() {
        let is_added = is_added.get(token.line as usize - 1) == Some(&true);
        run = if is_added { run + 1 } else { 0 };
        *count = run;
    }
    runs
}

/// The files of the change with both versions of their tokens. A changed file that Git tracks
/// and that has no readable hunk, such as one with a new mode only, holds old code.
///
/// The second list has the changed files that were not read on one of the two sides. Without the
/// old text, old code looks new.
fn changed_files(
    root: &Path,
    base: &str,
    (changed, tracked): (&BTreeSet<&PathBuf>, &BTreeSet<PathBuf>),
    limits: &Duplicates,
) -> Result<(Vec<File>, Vec<Gap>), HarnessError> {
    let (mut files, mut unread) = (Vec::new(), Vec::new());
    for both in sides(&git::whole_file_diff(root, base, code::PATTERNS)?) {
        if !is_compared(&both.path, limits) {
            continue;
        }
        let mut file = File::new(&both.path, both.new.as_bytes());
        file.base = File::new(&both.path, both.old.as_bytes()).tokens;
        // A `--staged` run lists the staged files only; the rest of the branch is old code.
        if changed.contains(&both.path) {
            file.set_added(both.added);
            if [&both.old, &both.new]
                .map(String::as_bytes)
                .into_iter()
                .any(code::is_too_long)
            {
                unread.push(gap(&both.path, Reason::TooLarge));
            }
        }
        files.push(file);
    }
    for path in changed.iter().filter(|path| !tracked.contains(**path)) {
        let text = compared_text(&root.join(path));
        unread.extend(text.as_ref().err().map(|&reason| gap(path, reason)));
        if let Ok(Some(text)) = text {
            let mut file = File::new(path, &text);
            file.set_added(vec![true; text.split(|byte| *byte == b'\n').count()]);
            files.push(file);
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    unread.sort();
    Ok((files, unread))
}

fn gap(path: &Path, reason: Reason) -> Gap {
    Gap::file(&path.into(), reason)
}

/// The two versions of a file, and for each line of the new one whether the change adds it.
#[derive(Debug, Default)]
pub(super) struct Sides {
    pub(super) path: PathBuf,
    pub(super) old: String,
    pub(super) new: String,
    pub(super) added: Vec<bool>,
}

/// Reads a diff whose hunks hold the whole files.
pub(super) fn sides(diff: &str) -> Vec<Sides> {
    let mut found: Vec<Sides> = Vec::new();
    let mut in_text = false;
    for line in diff.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            in_text = false;
            found.push(Sides::default());
        }
        let Some(both) = found.last_mut() else {
            continue;
        };
        if in_text {
            both.add(line);
        } else if line.starts_with("@@ ") {
            in_text = true;
        } else if let Some(name) = line
            .strip_prefix("--- a/")
            .or_else(|| line.strip_prefix("+++ b/"))
        {
            // Git ends a name that holds a space with a tab.
            both.path = PathBuf::from(name.trim_end_matches(['\n', '\t']));
        }
    }
    found
}

impl Sides {
    /// Adds one line of a hunk.
    fn add(&mut self, line: &str) {
        let (mark, text) = line.split_at_checked(1).unwrap_or_default();
        match mark {
            "-" => self.old += text,
            "+" => {
                self.new += text;
                self.added.push(true);
            }
            " " => {
                self.old += text;
                self.new += text;
                self.added.push(false);
            }
            // Git can print an empty line without its leading space.
            "\n" => self.add(" \n"),
            // The note that the last line has no line break.
            _ => {}
        }
    }
}

/// The bytes of a plain file. `None` for a link, which would show its target twice, and for a
/// file that is gone.
pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
    plain_text(path).ok().flatten()
}

/// As [`read`], and why a file that is there gives no text.
fn plain_text(path: &Path) -> Result<Option<Vec<u8>>, Reason> {
    let known = |error: std::io::Error| {
        let is_gone = matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
        is_gone.then_some(None).ok_or(Reason::Unreadable)
    };
    match std::fs::symlink_metadata(path) {
        Ok(kind) if kind.is_file() => std::fs::read(path).map(Some).or_else(known),
        Ok(_) => Ok(None),
        Err(error) => known(error),
    }
}

/// As [`plain_text`], for a file whose tokens are needed.
fn compared_text(path: &Path) -> Result<Option<Vec<u8>>, Reason> {
    match plain_text(path)? {
        Some(text) if code::is_too_long(&text) => Err(Reason::TooLarge),
        text => Ok(text),
    }
}

/// Calls `found` for each run of `size` tokens inside one body, with its start, the hash of its
/// form and the hash of its text.
fn windows(tokens: &[Token], size: usize, mut found: impl FnMut(usize, u64, u64)) {
    const BASE: u64 = 0x9e37_79b9_7f4a_7c15;
    if tokens.len() < size {
        return;
    }
    let oldest = (0..size).fold(1_u64, |power, _| power.wrapping_mul(BASE));
    let (mut form, mut text, mut run) = (0_u64, 0_u64, 0);
    for (at, token) in tokens.iter().enumerate() {
        if at > 0 && tokens[at - 1].body != token.body {
            (form, text, run) = (0, 0, 0);
        }
        form = form.wrapping_mul(BASE).wrapping_add(token.shape);
        text = text.wrapping_mul(BASE).wrapping_add(token.text);
        run += 1;
        if run > size {
            let first = tokens[at - size];
            form = form.wrapping_sub(first.shape.wrapping_mul(oldest));
            text = text.wrapping_sub(first.text.wrapping_mul(oldest));
        }
        if run >= size {
            found(at + 1 - size, form, text);
        }
    }
}

/// A place in the list of files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Place {
    file: usize,
    at: usize,
}

/// The forms of the windows of added code, without those that the change only moved. A copy
/// starts from one of them.
type Seeds = HashSet<u64>;

fn seeds(files: &[File], size: usize) -> Seeds {
    let mut growth: HashMap<u64, i64> = HashMap::new();
    for file in files {
        windows(&file.tokens, size, |at, form, _| {
            if file.filled.get(at) >= Some(&size) {
                growth.insert(form, 0);
            }
        });
    }
    for file in files {
        for (tokens, step) in [(&file.tokens, 1), (&file.base, -1)] {
            windows(tokens, size, |_, form, _| {
                if let Some(count) = growth.get_mut(&form) {
                    *count += step;
                }
            });
        }
    }
    growth.retain(|_, count| *count > 0);
    growth.into_keys().collect()
}

/// Adds each other source file of the project that holds one of the seeds. The files of the
/// change stay in front. The second list has those that were not read.
fn with_other_files(
    root: &Path,
    mut files: Vec<File>,
    (seeds, tracked): (&Seeds, &BTreeSet<PathBuf>),
    limits: &Duplicates,
) -> (Vec<File>, Vec<Gap>) {
    let changed: BTreeSet<&PathBuf> = files.iter().map(|file| &file.path).collect();
    let others: Vec<&PathBuf> = tracked
        .iter()
        .filter(|path| is_compared(path, limits) && !changed.contains(path))
        .collect();
    let next = AtomicUsize::new(0);
    let search = || {
        let (mut found, mut unread) = (Vec::new(), Vec::new());
        while let Some(path) = others.get(next.fetch_add(1, Ordering::Relaxed)) {
            let text = compared_text(&root.join(path));
            unread.extend(text.as_ref().err().map(|&reason| gap(path, reason)));
            let Ok(Some(text)) = text else {
                continue;
            };
            let file = File::new(path, &text);
            let mut holds = false;
            windows(&file.tokens, limits.min_tokens, |_, form, _| {
                holds |= seeds.contains(&form);
            });
            if holds {
                found.push(file);
            }
        }
        (found, unread)
    };
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let results: Vec<(Vec<File>, Vec<Gap>)> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..workers.min(8)).map(|_| scope.spawn(search)).collect();
        running
            .into_iter()
            .map(|worker| worker.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    });
    let (found, unread): (Vec<_>, Vec<_>) = results.into_iter().unzip();
    let mut found: Vec<File> = found.into_iter().flatten().collect();
    let mut unread: Vec<Gap> = unread.into_iter().flatten().collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    unread.sort();
    files.extend(found);
    (files, unread)
}

/// A block of new code and the place that holds it already.
struct Copy {
    new: Place,
    old: Place,
    length: usize,
    /// The count of names and values that both places write the same.
    same: usize,
    /// True when a third place holds the block too.
    elsewhere: bool,
}

/// The copies in file order, each block of new code once. Of two that overlap, the one with more
/// equal text stays.
fn copies(files: &[File], seeds: &Seeds, limits: &Duplicates) -> Vec<Copy> {
    // Most windows are in one place only. This small map keeps them out of the next one.
    let mut repeats: HashMap<u64, bool> = HashMap::new();
    for file in files {
        windows(&file.tokens, limits.min_tokens, |_, form, _| {
            if seeds.contains(&form) {
                let again = repeats.entry(form).and_modify(|again| *again = true);
                again.or_insert(false);
            }
        });
    }
    // The first new places and the first of all places of each window: of its form, and of its
    // exact text. So an equal block is compared also when many functions share its form.
    let mut places: HashMap<u64, (Vec<Place>, Vec<Place>)> = HashMap::new();
    for (index, file) in files.iter().enumerate() {
        windows(&file.tokens, limits.min_tokens, |at, form, text| {
            if repeats.get(&form) != Some(&true) {
                return;
            }
            let place = Place { file: index, at };
            for hash in [form, text] {
                let (new, all) = places.entry(hash).or_default();
                if new.len() < COPIES && file.filled.get(at) >= Some(&limits.min_tokens) {
                    new.push(place);
                }
                if all.len() < COPIES {
                    all.push(place);
                }
            }
        });
    }
    let mut pairs: Vec<(Place, Place)> = places
        .values()
        .flat_map(|(new, all)| {
            new.iter()
                .flat_map(|new| all.iter().map(|old| (*new, *old)))
        })
        .filter(|(new, old)| new != old)
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    // Where the last block ended, for each pair of files and distance between the two places.
    let mut done: HashMap<(usize, usize, usize), usize> = HashMap::new();
    let mut found: Vec<Copy> = Vec::new();
    for (new, old) in pairs {
        let line = (new.file, old.file, new.at.wrapping_sub(old.at));
        if done.get(&line).is_some_and(|end| *end > new.at) {
            continue;
        }
        // A gap counts only in a copy of old code. Else one edit in two old copies looks new.
        let (left, right) = (&files[new.file], &files[old.file]);
        let is_old = |at: usize| right.added.get(at).is_none_or(|run| *run == 0);
        let added = if (old.at..old.at + limits.min_tokens).all(is_old) {
            &left.filled
        } else {
            &left.added
        };
        if added[new.at] < limits.min_tokens {
            continue;
        }
        let copy = longest(files, added, new, old);
        done.insert(line, copy.new.at + copy.length);
        found.extend(Some(copy).filter(|copy| copy.is_finding(files, limits)));
    }
    found.sort_by_key(|copy| (std::cmp::Reverse(copy.same), copy.new, copy.old));
    let mut listed: Vec<Copy> = Vec::new();
    for copy in found {
        let is_mirror = |other: &Copy| {
            other.holds(other.old, &copy, copy.new) && other.holds(other.new, &copy, copy.old)
        };
        if listed.iter().any(is_mirror) {
            continue;
        }
        let is_same_code = |other: &&mut Copy| other.holds(other.new, &copy, copy.new);
        match listed.iter_mut().find(is_same_code) {
            Some(other) => other.elsewhere = true,
            None => listed.push(copy),
        }
    }
    listed.sort_by_key(|copy| copy.new);
    listed
}

/// The longest block of added code around `new` that has the form of the code around `old`.
fn longest(files: &[File], added: &[usize], new: Place, old: Place) -> Copy {
    let (left, right) = (&files[new.file], &files[old.file]);
    let bodies = (left.tokens[new.at].body, right.tokens[old.at].body);
    let equal = |a: usize, b: usize| {
        left.tokens
            .get(a)
            .zip(right.tokens.get(b))
            .is_some_and(|(x, y)| x.shape == y.shape && (x.body, y.body) == bodies && added[a] > 0)
    };
    let before = (1..=new.at.min(old.at))
        .take_while(|back| equal(new.at - back, old.at - back))
        .count();
    let after = (0..left.tokens.len())
        .take_while(|step| equal(new.at + step, old.at + step))
        .count();
    let (new, old) = (
        Place {
            at: new.at - before,
            ..new
        },
        Place {
            at: old.at - before,
            ..old
        },
    );
    let mut length = before + after;
    if new.file == old.file {
        // Two copies that overlap are one block that repeats itself.
        length = length.min(new.at.abs_diff(old.at));
    }
    let same = (0..length)
        .filter(|step| {
            let token = left.tokens[new.at + step];
            token.can_differ() && token.text == right.tokens[old.at + step].text
        })
        .count();
    Copy {
        new,
        old,
        length,
        same,
        elsewhere: false,
    }
}

impl Copy {
    /// The limits of the project and the two rules against text that is only alike.
    fn is_finding(&self, files: &[File], limits: &Duplicates) -> bool {
        // With both places in added lines, the later one is the copy.
        let old = &files[self.old.file];
        let both_new = old.added.get(self.old.at) >= Some(&self.length);
        if self.length < limits.min_tokens || (both_new && self.new < self.old) {
            return false;
        }
        let tokens = &files[self.new.file].tokens[self.new.at..self.new.at + self.length];
        let names = tokens.iter().filter(|token| token.can_differ()).count();
        let mut forms = HashSet::new();
        windows(tokens, FORM, |_, form, _| {
            forms.insert(form);
        });
        let (first, last) = self.lines(files, self.new);
        last - first + 1 >= limits.min_lines
            && self.same * 100 >= names * SAME_NAMES
            && forms.len() * 100 >= self.length.min(2 * limits.min_tokens) * VARIETY
    }

    /// True when the block of `self` at `mine` holds more than half of the block of `other` at
    /// `its`.
    fn holds(&self, mine: Place, other: &Self, its: Place) -> bool {
        let start = mine.at.max(its.at);
        let end = (mine.at + self.length).min(its.at + other.length);
        mine.file == its.file && end.saturating_sub(start) * 2 > other.length
    }

    /// The first and the last line of the block at `place`.
    fn lines(&self, files: &[File], place: Place) -> (u32, u32) {
        let tokens = &files[place.file].tokens;
        (
            tokens[place.at].line,
            tokens[place.at + self.length - 1].line,
        )
    }

    fn finding(&self, files: &[File], limits: &Duplicates) -> Finding {
        let (first, last) = self.lines(files, self.new);
        let (old_first, old_last) = self.lines(files, self.old);
        let count = last - first + 1;
        let elsewhere = if self.elsewhere {
            ", also elsewhere"
        } else {
            ""
        };
        Finding {
            promoted_warning: false,
            test_id: None,
            columns: None,
            qm: QM.to_owned(),
            path: Some(files[self.new.file].path.clone()),
            line: Some(first),
            value: Some(format!("{count} lines")),
            limit: Some(format!("{} lines", limits.min_lines)),
            message: format!(
                "lines {first}-{last} repeat {}:{old_first}-{old_last} ({count} lines){elsewhere}",
                walk::path_text(&files[self.old.file].path),
            ),
            fix: "call that code, or move it to one function that both places call".to_owned(),
        }
    }
}

/// Each [`TRAILER`] of the branch that meets QM-91: a file, then the reason.
fn accepted(ctx: &CheckContext<'_>, base: &str) -> Result<Vec<String>, HarnessError> {
    let rules = &ctx.policy.commits;
    let commits = git::commits(ctx.root, base)?;
    Ok(commits
        .iter()
        .flat_map(|commit| trailers::find(&commit.message, TRAILER))
        .filter(|value| {
            trailers::meets_rules_with(value, rules.trailer_min_words, &rules.trailer_blocklist)
        })
        .collect())
}

#[cfg(test)]
mod tests;
