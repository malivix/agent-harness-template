//! `test-integrity` (QM-40): what the tests of a change no longer prove, in each language.
//!
//! The check reads the changed files at both ends of the change as text (`proofs`) and names:
//!
//! - an assertion that is gone or compares something else, such as an expected value that was
//!   edited to match the code;
//! - a test that is gone;
//! - a new skip.
//!
//! The whole change is one pool, so an assertion or a test that moved is no finding, and neither
//! is a test with a new name and the same body. For the same reason a test can lose an assertion
//! unseen when the change adds the same text elsewhere.
//!
//! No finding fails a run (the owner's decision of 2026-12-02). A `Test-change:` trailer on the
//! branch moves the findings to `QM_DISCLOSED`, for a project that gates QM-40.

pub(super) mod proofs;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::checks::duplicates::code::Language;
pub(crate) use crate::checks::duplicates::code::PATTERNS;
use crate::checks::{CheckContext, CheckOutput, duplicates};
use crate::exit::HarnessError;
use crate::record::Finding;
use crate::{git, trailers};
use proofs::{Kind, Proof};

const QM: &str = "QM-40";
/// The measure of a finding that a `Test-change:` trailer explains.
const QM_DISCLOSED: &str = "QM-40.disclosed";
const FIX: &str = "restore it, or add a Test-change: trailer that says why";
/// How many characters of an assertion a finding shows.
const SHOWN: usize = 120;

/// Runs the check.
///
/// # Errors
///
/// Returns the error of git, and [`HarnessError::Environment`] for a file that cannot be read.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    // Without a merge base the planner runs this check only when `HEAD` is that commit.
    let base = ctx.merge_base.unwrap_or("HEAD");
    let diff = git::whole_file_diff(ctx.root, base, PATTERNS)?;
    let (mut examined, old, mut new) = read_sides(&diff);
    // The diff already covers tracked tests. Only new code needs an index lookup.
    let mut code = ctx
        .changed_files
        .iter()
        .filter(|path| Language::of(path).is_some())
        .peekable();
    let tracked = if code.peek().is_some() {
        git::tracked_files(ctx.root)?
    } else {
        BTreeSet::new()
    };
    for path in code.filter(|path| !tracked.contains(*path)) {
        let full = ctx.root.join(path);
        let Some(bytes) = crate::config::present(&full, std::fs::read(&full))? else {
            continue;
        };
        if let Some(found) = proofs::read(path, &String::from_utf8_lossy(&bytes)) {
            examined += 1;
            new.extend(located(path, found));
        }
    }
    let mut output = CheckOutput {
        examined,
        skipped: (examined == 0).then(|| "no compared code changed".to_owned()),
        findings: compared(&old, &new),
        ..CheckOutput::default()
    };
    if !output.findings.is_empty() && explained(ctx, base)? {
        for found in &mut output.findings {
            QM_DISCLOSED.clone_into(&mut found.qm);
        }
    }
    Ok(output.whole())
}

/// True when the file `text` at `path` holds a test, also one that is skipped.
pub(crate) fn holds_test(path: &Path, text: &str) -> bool {
    let proofs = proofs::read(path, text).unwrap_or_default();
    proofs.iter().any(|proof| proof.kind == Kind::Test)
}

/// True when the file `text` at `path` holds a test that is not turned off. A test for one platform
/// counts: it runs there.
pub(crate) fn holds_running_test(path: &Path, text: &str) -> bool {
    let proofs = proofs::read(path, text).unwrap_or_default();
    let is_off = |name: &str| {
        proofs.iter().any(|proof| {
            proof.kind == Kind::Skip && proof.test == name && !proof.text.starts_with("#[cfg(")
        })
    };
    let mut tests = proofs.iter().filter(|proof| proof.kind == Kind::Test);
    tests.any(|test| !is_off(&test.text))
}

/// True when a change weakens a test, by its [`git::whole_file_diff`].
pub(crate) fn weakens(diff: &str) -> bool {
    let (_, old, new) = read_sides(diff);
    !compared(&old, &new).is_empty()
}

/// The number of compared files in `diff`, and what their old and new versions prove.
fn read_sides(diff: &str) -> (u64, Vec<Located>, Vec<Located>) {
    let (mut examined, mut old, mut new) = (0, Vec::new(), Vec::new());
    for both in duplicates::sides(diff) {
        let read = |text| proofs::read(&both.path, text);
        if let (Some(before), Some(after)) = (read(&both.old), read(&both.new)) {
            examined += 1;
            old.extend(located(&both.path, before));
            new.extend(located(&both.path, after));
        }
    }
    (examined, old, new)
}

/// What `new` no longer proves, and its new skips.
fn compared(old: &[Located], new: &[Located]) -> Vec<Finding> {
    let lost = left(
        old.iter().filter(|(_, proof)| proof.kind != Kind::Skip),
        new,
    );
    let lost = without_renamed(lost, &left(tests(new), old));
    let known: BTreeSet<&str> = tests(old).map(|(_, proof)| proof.text.as_str()).collect();
    // A new test for one platform is no skip. A test that ran on all of them is.
    let is_new_skip = |(_, proof): &&Located| {
        proof.kind == Kind::Skip
            && (known.contains(proof.test.as_str()) || !proof.text.starts_with("#[cfg("))
    };
    let skips = left(new.iter().filter(is_new_skip), old);
    findings(&lost, new).chain(findings(&skips, new)).collect()
}

type Located = (PathBuf, Proof);

fn located(path: &Path, proofs: Vec<Proof>) -> impl Iterator<Item = Located> {
    proofs.into_iter().map(|proof| (path.to_path_buf(), proof))
}

/// Those of `from` that have no equal in `to`, one for one. An equal in the same test comes
/// first, so a test that did not change loses nothing to another one. Tests with one name in two
/// files are two tests; [`without_renamed`] knows one that moved by its body.
fn left<'a>(from: impl Iterator<Item = &'a Located>, to: &[Located]) -> Vec<&'a Located> {
    let mut near: BTreeMap<(&Path, &str, Kind, &str), usize> = BTreeMap::new();
    for (path, proof) in to {
        let key = (path.as_path(), &*proof.test, proof.kind, &*proof.text);
        *near.entry(key).or_default() += 1;
    }
    let rest: Vec<_> = from
        .filter(|(path, proof)| {
            let key = (path.as_path(), &*proof.test, proof.kind, &*proof.text);
            !take(&mut near, &key)
        })
        .collect();
    let mut far: BTreeMap<(Kind, &str), usize> = BTreeMap::new();
    for ((_, _, kind, text), count) in near {
        if kind != Kind::Test {
            *far.entry((kind, text)).or_default() += count;
        }
    }
    rest.into_iter()
        .filter(|(_, proof)| !take(&mut far, &(proof.kind, &*proof.text)))
        .collect()
}

/// Takes one `key` from `pool`, when there is one.
fn take<K: Ord>(pool: &mut BTreeMap<K, usize>, key: &K) -> bool {
    let count = pool.get_mut(key).filter(|count| **count > 0);
    count.is_some_and(|count| {
        *count -= 1;
        true
    })
}

fn tests(all: &[Located]) -> impl Iterator<Item = &Located> {
    all.iter().filter(|(_, proof)| proof.kind == Kind::Test)
}

/// `lost` without the tests that only have a new name: one of the `added` tests has the same body.
fn without_renamed<'a>(lost: Vec<&'a Located>, added: &[&Located]) -> Vec<&'a Located> {
    let mut bodies: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, proof) in added {
        *bodies.entry(&proof.body).or_default() += 1;
    }
    lost.into_iter()
        .filter(|(_, proof)| proof.kind != Kind::Test || !take(&mut bodies, &proof.body.as_str()))
        .collect()
}

/// One finding for each test: a removed test says it all, so its assertions are not listed. A lost
/// assertion points to its test in `new`.
fn findings(lost: &[&Located], new: &[Located]) -> impl Iterator<Item = Finding> {
    let gone: BTreeSet<(&PathBuf, &str)> = lost
        .iter()
        .filter(|(_, proof)| proof.kind == Kind::Test)
        .map(|(path, proof)| (path, proof.text.as_str()))
        .collect();
    let mut groups: BTreeMap<(&PathBuf, &str, Kind), Vec<&Proof>> = BTreeMap::new();
    for (path, proof) in lost {
        if proof.kind == Kind::Test || !gone.contains(&(path, proof.test.as_str())) {
            let group = groups.entry((path, &proof.test, proof.kind));
            group.or_default().push(proof);
        }
    }
    let mut lines: BTreeMap<(&PathBuf, &str), u32> = BTreeMap::new();
    for (path, proof) in tests(new) {
        lines.entry((path, &proof.text)).or_insert(proof.line);
    }
    let rows = groups.into_iter().map(|((path, test, kind), proofs)| {
        let name = if test.is_empty() { "the file" } else { test };
        let shown: String = proofs[0].text.chars().take(SHOWN).collect();
        let more = match proofs.len() {
            1 => String::new(),
            count => format!(" and {} more", count - 1),
        };
        let message = match kind {
            Kind::Test => format!("test {name} was removed"),
            Kind::Skip => format!("{name} has the new skip `{shown}`{more}"),
            Kind::Assertion => format!("{name} no longer has `{shown}`{more}"),
        };
        let line = if kind == Kind::Skip {
            Some(proofs[0].line)
        } else {
            lines.get(&(path, test)).copied()
        };
        Finding {
            promoted_warning: false,
            test_id: None,
            columns: None,
            qm: QM.to_owned(),
            path: Some(path.clone()),
            line,
            value: None,
            limit: None,
            message,
            fix: FIX.to_owned(),
        }
    });
    rows.collect::<Vec<_>>().into_iter()
}

/// True when a commit of the branch explains changed tests, with a value that meets QM-91.
fn explained(ctx: &CheckContext<'_>, base: &str) -> Result<bool, HarnessError> {
    let policy = &ctx.policy.commits;
    Ok(git::commits(ctx.root, base)?.iter().any(|commit| {
        trailers::find(&commit.message, &policy.test_change_trailer)
            .iter()
            .any(|value| {
                trailers::meets_rules_with(
                    value,
                    policy.trailer_min_words,
                    &policy.trailer_blocklist,
                )
            })
    }))
}

#[cfg(test)]
mod tests;
