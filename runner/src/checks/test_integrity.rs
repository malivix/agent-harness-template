//! `test-integrity` (QM-40): tests the branch weakened against the merge base.
//!
//! The check reads the tests and test helpers ([`inventory`]) of every workspace member, at the
//! head through the working tree and at the merge base by Git blob ID. Both sides follow
//! the module tree ([`crate::checks::tree`]), and the merge-base members and targets come from
//! [`merge_base`]. `examined` counts test functions at the head. In CI, a larger count
//! of selected head cases includes generated tests when the source parses.
//! [`matching`] pairs the two sides and finds:
//!
//! - a test that is gone, from its file, from the module tree or with its member;
//! - a key defined more times at the head than at the merge base;
//! - a test or a helper with fewer assertions, or a helper with assertions that is gone;
//! - a test or a helper that no longer compares what it compared, such as an expected value
//!   edited to match the code;
//! - a test that gained a skip, also a gate on a module that leads to it;
//! - a test that gained a `return` or a `?` before its first assertion ([`QM_EARLY_EXIT`]).
//!
//! In each changed member manifest it finds a switch that turns tests off, or a dropped test
//! target ([`manifest`]). In the fast tier a branch commit with a `Test-change:` trailer that
//! meets QM-91 discloses the findings: they move to [`QM_DISCLOSED`], a report row, and stay in
//! the record. With `--ci` a finding moves to [`QM_APPROVED`], a report row, when a code owner
//! of its path approved the head commit ([`protected_diff::owner_approved_head`]),
//! by a review. The CI run also compares the tests that
//! `cargo nextest list` reports at the head and at the merge base ([`listing`]).
//!
//! The owner decided on 2026-11-29 that the owner no longer reviews agent pull requests. So
//! with `--ci` and the same trailer on the branch, a finding with no approval goes to
//! [`QM_UNAPPROVED`], a report row, and never fails the run. As in the fast tier, the one
//! trailer covers every finding of the branch. Since the owner's decision of 2026-12-02 the
//! QM-40 rows report too, so no finding of this step fails a run.
//!
//! A syntax error at the head is a finding, and neither the trailer nor an approval passes
//! it. Tests that a `macro_rules!` call generates are out of the syntax compare, because the
//! tree holds only the call. The CI compare sees them.

pub mod inventory;
pub mod listing;
pub mod manifest;
pub mod matching;
pub mod merge_base;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::checks::phases::Phase;
use crate::checks::{CheckContext, CheckOutput, members, protected_diff, tree};
use crate::exit::HarnessError;
use crate::git::{self, Changes};
use crate::record::Finding;
use crate::syntax::{self, Parsed};
use crate::trailers;

pub use listing::no_longer_listed;

use inventory::{ItemKind, TestItem};
use matching::Move;

/// The measure of the exact parts.
pub const QM: &str = "QM-40";
/// The measure of the early-exit part.
pub const QM_EARLY_EXIT: &str = "QM-40.early-exit";
/// The measure of a finding a `Test-change:` trailer disclosed in the fast tier.
pub const QM_DISCLOSED: &str = "QM-40.disclosed";
/// The measure of a finding a code owner's approval of the head commit passed in CI.
pub const QM_APPROVED: &str = "QM-40.approved";
/// The measure of a finding a `Test-change:` trailer disclosed in CI with no code owner's
/// approval of the head commit, a report row since the owner's decision of 2026-11-29.
pub const QM_UNAPPROVED: &str = "QM-40.unapproved";
/// The fix line of every finding.
pub const FIX: &str = "restore the test, or add a Test-change: trailer that says why";
// The trailer that discloses a weakened test is `[commits] test_change_trailer` of the
// merge-base `harness/project.toml` (`Test-change` by default).

/// Runs the check.
///
/// # Errors
///
/// Returns the error of `cargo metadata`, of git, of reading a file, or with `--ci` of
/// `cargo nextest list`.
pub fn run(
    ctx: &CheckContext<'_>,
    check: &mut crate::checks::CheckRun,
) -> Result<CheckOutput, HarnessError> {
    match (ctx.ci, ctx.merge_base) {
        (true, Some(base)) => {
            let head = check.measure(Phase::HeadList, |deadline, main| {
                let text = listing::list_with_deadline(ctx.root, main, deadline)?;
                listing::running(&text)
            })?;
            let base_cases =
                listing::merge_base_with(ctx.root, base, check, |text| listing::running(&text))?;
            check.measure(Phase::Compare, |_, _| {
                compare_listings(ctx, &head, base_cases.as_ref())
            })
        }
        _ => compare(ctx),
    }
}

#[cfg(test)]
fn with_listings(
    ctx: &CheckContext<'_>,
    head: &str,
    base: Option<&str>,
) -> Result<CheckOutput, HarnessError> {
    let head = listing::running(head)?;
    let base = base.map(listing::running).transpose()?;
    compare_listings(ctx, &head, base.as_ref())
}

/// Use the merge-base manifest for a removed package so code owners can review the finding.
fn compare_listings(
    ctx: &CheckContext<'_>,
    head: &BTreeSet<listing::Listed>,
    base: Option<&BTreeSet<listing::Listed>>,
) -> Result<CheckOutput, HarnessError> {
    let mut manifests = BTreeMap::new();
    let (mut output, moves) = compare_with_moves(ctx, Some(&mut manifests), head.len())?;
    let mut listed = listing::missing(base, head, &moves, &manifests);
    mark_approved(ctx, &mut listed);
    if let Some(rev) = ctx.merge_base
        && ctx.ci
        && !listed.is_empty()
        && trailer_on_branch(ctx, rev)?
    {
        mark_unapproved(&mut listed);
    }
    output.findings.extend(listed);
    Ok(output)
}

/// The check without the CI test listing: the syntax and manifest compare and the trailer.
///
/// # Errors
///
/// As [`run`], without the `cargo nextest list` part.
pub fn compare(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    compare_with_moves(ctx, None, 0).map(|(output, _)| output)
}

fn compare_with_moves(
    ctx: &CheckContext<'_>,
    mut manifests: Option<&mut BTreeMap<String, PathBuf>>,
    listed_at_head: usize,
) -> Result<(CheckOutput, Vec<Move>), HarnessError> {
    let all = members::members(ctx.root)?;
    let (head, broken) = head_items(ctx.root, &all)?;
    let tests = head
        .iter()
        .filter(|item| item.kind == ItemKind::Test)
        .count();
    // A selected test can appear in both inventories. Take a lower bound.
    // A list cannot compensate for a source file that failed to parse.
    let examined = if broken.is_empty() {
        tests.max(listed_at_head)
    } else {
        tests
    };
    let mut output = CheckOutput {
        examined: u64::try_from(examined).unwrap_or(u64::MAX),
        findings: Vec::new(),
        ..CheckOutput::default()
    };
    let mut moves = Vec::new();
    if let Some(base) = ctx.merge_base {
        let revision = merge_base::Revision::new(ctx.root, base)?;
        let members = merge_base::members(&revision, &all)?;
        let matched = matching::compare(&merge_base_items(&revision, &members)?, &head);
        if let Some(paths) = &mut manifests {
            paths.extend(members.into_iter().map(|m| (m.name, m.manifest)));
        }
        moves = matched.moves;
        output.findings = matched.findings;
        let changed: BTreeSet<PathBuf> =
            git::changed_files(ctx.root, Some(base), Changes::WorkingTree)?
                .into_iter()
                .collect();
        output
            .findings
            .extend(manifest_findings(ctx.root, &revision, &all, &changed)?);
        revision.finish()?;
        let disclosed = !output.findings.is_empty() && trailer_on_branch(ctx, base)?;
        if !ctx.ci && disclosed {
            for found in &mut output.findings {
                QM_DISCLOSED.clone_into(&mut found.qm);
            }
        }
        mark_approved(ctx, &mut output.findings);
        if ctx.ci && disclosed {
            mark_unapproved(&mut output.findings);
        }
    }
    // Prefer the current manifest when a package moved.
    if let Some(paths) = manifests {
        paths.extend(all.into_iter().map(|m| (m.name, m.manifest)));
    }
    output.findings.extend(broken);
    Ok((output, moves))
}

/// Moves each finding to [`QM_APPROVED`] on a CI run whose head commit a code owner of the
/// finding's path approved.
fn mark_approved(ctx: &CheckContext<'_>, findings: &mut [Finding]) {
    if !ctx.ci {
        return;
    }
    for found in findings {
        if protected_diff::approved(ctx.approval, found.path.as_deref()) {
            QM_APPROVED.clone_into(&mut found.qm);
        }
    }
}

/// Moves each finding still on a gate row to [`QM_UNAPPROVED`]. A CI run calls it when a
/// `Test-change:` trailer disclosed the findings, so only the owner's approval is missing.
/// The owner decided on 2026-11-29 that the owner no longer reviews agent pull requests.
fn mark_unapproved(findings: &mut [Finding]) {
    for found in findings
        .iter_mut()
        .filter(|found| found.qm == QM || found.qm == QM_EARLY_EXIT)
    {
        QM_UNAPPROVED.clone_into(&mut found.qm);
    }
}

/// The tests and helpers of `all` at the head, and a finding for each file that does not parse.
fn head_items(
    root: &Path,
    all: &[members::Member],
) -> Result<(Vec<TestItem>, Vec<Finding>), HarnessError> {
    let mut head = Vec::new();
    let mut broken = Vec::new();
    for member in all {
        for file in tree::load(root, member)?.files {
            match &file.parsed {
                Parsed::File(parsed) => {
                    head.extend(inventory::package_items(
                        &member.name,
                        parsed,
                        &file.path,
                        file.context,
                    )?);
                }
                Parsed::Broken(fault) => {
                    broken.push(syntax::broken_finding(QM, &file.path, fault));
                }
            }
        }
    }
    Ok((head, broken))
}

/// The tests and helpers of every member at the merge base. A file that does not parse there
/// gives none.
fn merge_base_items(
    revision: &merge_base::Revision<'_>,
    members: &[members::Member],
) -> Result<Vec<TestItem>, HarnessError> {
    let mut found = Vec::new();
    for member in members {
        for file in tree::load_from(revision, member)?.files {
            if let Parsed::File(parsed) = &file.parsed {
                found.extend(inventory::package_items(
                    &member.name,
                    parsed,
                    &file.path,
                    file.context,
                )?);
            }
        }
    }
    Ok(found)
}

/// The findings of each changed member manifest and of the root manifest.
fn manifest_findings(
    root: &Path,
    revision: &merge_base::Revision<'_>,
    all: &[members::Member],
    changed: &BTreeSet<PathBuf>,
) -> Result<Vec<Finding>, HarnessError> {
    let mut manifests: BTreeSet<&Path> =
        all.iter().map(|member| member.manifest.as_path()).collect();
    manifests.insert(Path::new("Cargo.toml"));
    let mut findings = Vec::new();
    for manifest_path in manifests
        .into_iter()
        .filter(|path| changed.contains(*path) && root.join(path).is_file())
    {
        let old = revision
            .text(manifest_path)?
            .and_then(|source| manifest::read(&source).ok())
            .unwrap_or_default();
        let path = root.join(manifest_path);
        let source = std::fs::read_to_string(&path).map_err(|error| HarnessError::Environment {
            what: format!("cannot read {}: {error}", path.display()),
            install: "check the file permissions and that the file is UTF-8 text".to_owned(),
        })?;
        let new = manifest::read(&source).map_err(|message| HarnessError::Config {
            path: manifest_path.to_path_buf(),
            line: None,
            message,
        })?;
        findings.extend(
            manifest::weakened(&old, &new)
                .into_iter()
                .map(|message| Finding {
                    qm: QM.to_owned(),
                    path: Some(manifest_path.to_path_buf()),
                    line: None,
                    value: None,
                    limit: None,
                    message,
                    fix: FIX.to_owned(),
                }),
        );
    }
    Ok(findings)
}

/// True when a commit of the branch since `base` carries the test-change trailer of the
/// trusted policy, with a value that meets QM-91.
fn trailer_on_branch(ctx: &CheckContext<'_>, base: &str) -> Result<bool, HarnessError> {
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
