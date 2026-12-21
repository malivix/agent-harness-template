//! `protected-diff` (QM-108): protected paths the branch changed, and the paths and lines no
//! branch may change.
//!
//! The check reads every path that differs from the merge base, committed or not. `examined`
//! is the count of those paths. Each of these is a finding:
//!
//! - a path that the `[protected]` globs of `harness/protected.toml` match ([harness.md section
//!   9]);
//! - a path under `.worktrees/`, which holds other checkouts and never belongs in a diff. It
//!   always gates, and no approval passes it;
//! - a path under `.harness/` or `.artifacts/`, the local state, such as the pinned tools a
//!   step or a listing runs. It also always gates, so a forced add of a tool fails;
//! - a line that a `[[deny_content]]` rule matches and that is new against the merge base,
//!   such as an ADR moved to Accepted, and a second status line in one ADR. The fix is the
//!   owner's.
//!
//! Paths match the rule globs and the `.worktrees` prefix without regard to case on every
//! platform. Each finding needs a code owner of its own path, the last matching rule of
//! `.github/CODEOWNERS` at the merge base ([`crate::github::CodeOwners`]).
//!
//! The rules come from the merge base, so a branch cannot narrow the list it is checked
//! against: the `[[protected]]` groups with `approval = "owner"` and the `[[deny_content]]`
//! rules of `harness/policy.toml` (a template project), else `harness/protected.toml` (nexo),
//! else `harness/guard.toml` of a merge base from before the guard was removed. A merge base
//! with none of them, such as the first scaffold, gets the compiled-in floor: the core paths
//! and the `adr-accept` rule. The head copy never counts.
//!
//! A finding moves to [`QM_APPROVED`], a report row, when [`owner_approved_head`] is true for
//! the [`Approval`] of the run ([harness.md section 15.2]): the owner's review of the head
//! commit on the forge. Legacy statuses have no effect. CI reports protected and core
//! changes for review. Existing projects keep their configured stages. Local state and
//! changes to accepted decisions stay on the gate row.
//!
//! A changed path that a glob of [`CORE_PATHS`] or [`CORE_FLOOR`] matches, `harness/gates.toml`
//! among them, is a core path. The floor is compiled in; `[critical] paths` and `[core] paths`
//! of the merge base's policy file add to it.
//!
//! Only `verify --ci` on a pull request builds an approval, so the step
//! sits in the full tier with `defer_to_ci = true`.
//!
//! With no `.github/CODEOWNERS` at the merge base the owner list is empty. Then no review
//! approves anything, and the check fails closed until the owner adds that file.
//!
//! [harness.md section 9]: ../../../docs/standards/harness.md
//! [harness.md section 15.2]: ../../../docs/standards/harness.md

use std::path::{Path, PathBuf};

use crate::checks::{Approval, CheckContext, CheckOutput};
use crate::exit::HarnessError;
use crate::git::{self, Changes};
use crate::github::{Review, Status};
use crate::record::Finding;
use crate::verify::plan::Place;

mod protected_rules;
use protected_rules::ProtectedRules;

/// The measure of the gate step.
pub const QM: &str = "QM-108";
/// The measure of a finding a code owner's approval of the head commit passed, a report row.
pub const QM_APPROVED: &str = "QM-108.approved";
/// The measure of a protected path with no code owner's approval of the head commit in a CI
/// pull request run. Projects choose whether this reports or gates.
pub const QM_UNAPPROVED: &str = "QM-108.unapproved";
/// The measure of a core change in a CI pull request run with no owner approval of the head
/// commit. Projects choose whether this reports or gates.
pub const QM_CORE: &str = "QM-108.core";
/// The measure of a protected or core change in a run with no approval to read, such as a
/// local run. It is a report row, since only CI reads the owner's approval.
pub const QM_CORE_LOCAL: &str = "QM-108.core-local";
/// The core paths of harness.md section 15.1, plus the gates file and its parser. A change to
/// one is a `QM-108.core` report row (owner decision 2026-12-02). The check runs from the
/// merge-base build, so a branch cannot shrink this list for its own run.
pub const CORE_PATHS: &[&str] = &[
    // The runner.
    "xtask/src/verify.rs",
    "xtask/src/verify/**",
    "xtask/src/commands/verify.rs",
    "xtask/src/commands/verify/**",
    // The entry and the exit code.
    "xtask/src/main.rs",
    "xtask/src/lib.rs",
    "xtask/src/commands.rs",
    "xtask/src/exit.rs",
    "xtask/src/exit/**",
    // The check registry.
    "xtask/src/checks.rs",
    "xtask/src/checks/check_entry.rs",
    "xtask/src/checks/check_output.rs",
    // The core checks.
    "xtask/src/checks/protected_diff.rs",
    "xtask/src/checks/test_integrity.rs",
    "xtask/src/checks/test_integrity/**",
    "xtask/src/checks/commits.rs",
    "xtask/src/checks/approval.rs",
    "xtask/src/github.rs",
    "xtask/src/github/**",
    // The gates file and its parser. The two parser globs are Proposed in harness.md 15.1.
    "harness/gates.toml",
    "xtask/src/config/gates.rs",
    "xtask/src/config/gates/**",
    // The build and the CI entry.
    "xtask/Cargo.toml",
    "xtask/**/build.rs",
    "Cargo.toml",
    "Cargo.lock",
    ".cargo/config.toml",
    ".github/workflows/**",
];
/// Core paths every project has on top of [`CORE_PATHS`]: the critical list of design D-6
/// (the policy, gate, quality and tool files, the project file with its runner pin, CI,
/// CODEOWNERS and the git hooks). With [`CORE_PATHS`] they are the compiled-in floor, which no
/// config can shrink; `[critical] paths` and `[core] paths` of the merge base's policy file
/// only add to it. `harness sync` writes each of them into CODEOWNERS.
pub const CORE_FLOOR: &[&str] = &[
    "harness/policy.toml",
    "harness/project.toml",
    "harness/gates.toml",
    "harness/quality.toml",
    "harness/tools.toml",
    ".github/workflows/**",
    ".github/CODEOWNERS",
    "CODEOWNERS",
    "docs/CODEOWNERS",
    ".githooks/**",
];

/// The prefix of the [`CORE_PATHS`] entries that name nexo's harness crate. It becomes
/// `[harness] crate_dir` of the trusted `harness/project.toml`; an empty `crate_dir` drops them.
const CRATE_PREFIX: &str = "xtask/";

/// The policy file whose `[core] paths` the check adds, read from the merge base.
const POLICY: &str = "harness/policy.toml";

/// The fix line of a protected or core path. Such a finding is a report: the change stays and a
/// code owner approves the head commit in review (ruling R-189).
pub const FIX_PATH: &str = "leave the change; a code owner approves it in review";
/// The fix line of a `.worktrees/`, `.harness/` or `.artifacts/` path.
pub const FIX_LOCAL: &str = "remove the path from the commit; keep local state out of Git";
/// The fix line of a finding whose head commit a code owner approved: a report row that asks
/// for nothing.
pub const FIX_APPROVED: &str = "no action; a code owner approved the head commit";
/// The fix line of an ADR that a commit marks Accepted.
pub const FIX_ACCEPT: &str = "set the status back to Proposed; only the owner sets Accepted";
/// The fix line of an ADR with a second status line.
pub const FIX_ONE_STATUS: &str = "keep one Status: line";
/// The fix line of a line that another content rule of the project matches.
pub const FIX_CONTENT: &str = "remove the added line that the message names";
/// The start of the reason of the ADR acceptance rule.
const ACCEPT_REASON: &str = "only the owner accepts an ADR";

/// The rules file, relative to the root.
const RULES: &str = "harness/protected.toml";
/// The rules file of a merge base from before the guard was removed (owner decision
/// 2026-12-02). Its `[protected]` and `[[deny_content]]` tables have the same shape.
const OLD_RULES: &str = "harness/guard.toml";
/// The folder of other checkouts.
const WORKTREES: &str = ".worktrees";
/// The folders of local state, such as the pinned tools that a step or a listing runs. They
/// are only ignored by git, so a branch could force-add a file there.
const LOCAL_STATE: &[&str] = &[".harness", ".artifacts"];
/// The message of a protected path with no owner approval at all.
const NO_APPROVAL: &str =
    "a protected path changed without a code owner's approval of the head commit";
/// The next step a run with no approval to read adds to a protected or core finding.
const LOCAL_NEXT: &str = "review this change against the project quality rows and forge rules";
/// The message of a protected path whose head commit a code owner approved.
const APPROVED: &str = "a protected path changed, and a code owner approved the head commit";
/// The message of a protected path whose owner approval names an older commit.
const STALE: &str = "the approval is not at the head commit";
/// The message of a core path with no owner approval of the head commit.
const CORE: &str = "a core path changed without the owner's approval of the head commit";
/// The message of a second status line in one ADR.
const MANY_STATUS: &str = "the ADR holds more than one status line";
/// The message of a `.worktrees/` path.
const WORKTREE: &str = "a path under .worktrees/ is in the diff";

/// Each changed path that is a finding, with what makes it one, in path order.
type Hits = Vec<(PathBuf, Hit)>;

/// A content-rule hit of one file: the 1-based line and the rule's reason.
type ContentHit = (Option<u32>, String);

/// What makes one changed path a finding.
enum Hit {
    Protected,
    /// A path of [`CORE_PATHS`]. It stands in for [`Hit::Protected`] on the same path.
    Core,
    Worktree,
    /// A path under one of [`LOCAL_STATE`], the folder in its lower-case spelling.
    LocalState(&'static str),
    /// A new line that a content rule matches, with the rule's reason.
    Content {
        line: Option<u32>,
        reason: String,
    },
}

/// Runs the gate: every finding on [`QM_APPROVED`] when a code owner of its path approved the
/// head commit. Otherwise a protected path is on [`QM_UNAPPROVED`], a report, and every other
/// finding is on [`QM`]. A `.worktrees/`, `.harness/` or `.artifacts/` path always gates.
///
/// # Errors
///
/// Returns the error of git, or [`HarnessError::Config`] for a rules file that does not parse.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let (examined, hits) = scan(ctx)?;
    let findings = hits
        .into_iter()
        .map(|(path, hit)| {
            let worktree = matches!(hit, Hit::Worktree | Hit::LocalState(_));
            // Preserve project stage choices and keep local state on the hard gate.
            let ci_rows = ctx.approval.is_some() || ctx.place == Place::CiPullRequest;
            let unapproved = match (&hit, ci_rows) {
                (Hit::Protected, true) => QM_UNAPPROVED,
                (Hit::Core, true) => QM_CORE,
                (Hit::Protected | Hit::Core, false) => QM_CORE_LOCAL,
                (Hit::Worktree | Hit::LocalState(_) | Hit::Content { .. }, _) => QM,
            };
            let no_head = ctx.approval.and_then(|given| given.head.as_ref().err());
            let (qm, protected) = if !worktree && approved(ctx.approval, Some(&path)) {
                (QM_APPROVED, APPROVED.to_owned())
            } else if let Some(reason) = no_head {
                (unapproved, format!("{NO_APPROVAL}, because {reason}"))
            } else if ctx
                .approval
                .is_some_and(|given| stale_approval(given, &path))
            {
                (unapproved, STALE.to_owned())
            } else if !ci_rows {
                (unapproved, format!("{NO_APPROVAL}; {LOCAL_NEXT}"))
            } else {
                (unapproved, NO_APPROVAL.to_owned())
            };
            finding(qm, path, hit, &protected)
        })
        .collect();
    Ok(CheckOutput {
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

/// True when a CI run's approval holds an approval of its head commit by a code owner of
/// `path`. A finding with no path has no owner, so it is never approved.
#[must_use]
pub fn approved(approval: Option<&Approval>, path: Option<&Path>) -> bool {
    match (approval, path) {
        (Some(approval), Some(path)) => approval.head.as_ref().is_ok_and(|head| {
            owner_approved_head(
                &approval.reviews,
                &approval.statuses,
                &approval.owners.owners_of(path),
                head,
            )
        }),
        _ => false,
    }
}

/// Only an owner review of this head counts. The latest deciding review of each owner
/// controls. Any outstanding change request vetoes approval. Ignore legacy statuses
/// even if an old caller supplies a verified success.
#[must_use]
pub fn owner_approved_head(
    reviews: &[Review],
    _statuses: &[Status],
    owners: &[String],
    head: &str,
) -> bool {
    let latest = latest_by_owner(reviews, owners);
    let by_review = latest
        .iter()
        .any(|review| review.state == "APPROVED" && review.commit_sha == head);
    !head.is_empty()
        && by_review
        && !latest
            .iter()
            .any(|review| review.state == "CHANGES_REQUESTED")
}

/// True when an owner of `path` has a latest deciding review that approves another commit.
fn stale_approval(approval: &Approval, path: &Path) -> bool {
    latest_by_owner(&approval.reviews, &approval.owners.owners_of(path))
        .iter()
        .any(|review| {
            review.state == "APPROVED"
                && approval
                    .head
                    .as_ref()
                    .is_ok_and(|head| &review.commit_sha != head)
        })
}

/// The latest deciding review of each owner that has one.
fn latest_by_owner<'a>(reviews: &'a [Review], owners: &[String]) -> Vec<&'a Review> {
    owners
        .iter()
        .filter(|owner| !owner.ends_with("[bot]"))
        .filter_map(|owner| {
            reviews.iter().rev().find(|review| {
                review.author.eq_ignore_ascii_case(owner)
                    && !review.author.ends_with("[bot]")
                    && matches!(
                        review.state.as_str(),
                        "APPROVED" | "CHANGES_REQUESTED" | "DISMISSED"
                    )
            })
        })
        .collect()
}

/// The finding of one hit. `protected` is the message of a protected path.
fn finding(qm: &str, path: PathBuf, hit: Hit, protected: &str) -> Finding {
    let (line, message, fix) = match hit {
        Hit::Protected => (None, protected.to_owned(), FIX_PATH),
        Hit::Core => (None, protected.replacen(NO_APPROVAL, CORE, 1), FIX_PATH),
        Hit::Worktree => (None, WORKTREE.to_owned(), FIX_LOCAL),
        Hit::LocalState(folder) => (
            None,
            format!("a path under {folder}/ is in the diff"),
            FIX_LOCAL,
        ),
        Hit::Content { line, reason } => {
            let fix = if reason == MANY_STATUS {
                FIX_ONE_STATUS
            } else if reason.starts_with(ACCEPT_REASON) {
                FIX_ACCEPT
            } else {
                FIX_CONTENT
            };
            (line, reason, fix)
        }
    };
    // An approval does not repair a file with a second status line: that row keeps its fix.
    let fix = if qm == QM_APPROVED && fix != FIX_ONE_STATUS {
        FIX_APPROVED
    } else {
        fix
    };
    Finding {
        qm: qm.to_owned(),
        path: Some(path),
        line,
        value: None,
        limit: None,
        message,
        fix: fix.to_owned(),
    }
}

/// The count of changed paths, and each hit in path order.
fn scan(ctx: &CheckContext<'_>) -> Result<(u64, Hits), HarnessError> {
    let Some(base) = ctx.merge_base else {
        return Ok((0, Vec::new()));
    };
    // The packs of the root and of every unit, as `harness sync` lists them in CODEOWNERS.
    let mut packs = ctx.policy.project.packs.clone();
    packs.extend(ctx.policy.units.iter().flat_map(|unit| unit.packs.clone()));
    let (rules, extra) = rules_at(ctx.root, base, &packs)?;
    let core = core_globs(&ctx.policy.harness.crate_dir, &extra);
    let changed = git::changed_files(ctx.root, Some(base), Changes::WorkingTree)?;
    let hits = hits_of((&rules, &core), ctx.root, base, &changed)?;
    Ok((u64::try_from(changed.len()).unwrap_or(u64::MAX), hits))
}

/// The hits of the changed paths. Paths, the `.worktrees` prefix included, match without
/// regard to case on every platform.
fn hits_of(
    (rules, core): (&ProtectedRules, &[String]),
    root: &Path,
    base: &str,
    changed: &[PathBuf],
) -> Result<Hits, HarnessError> {
    let mut hits = Vec::new();
    for path in changed {
        let first = path.components().next();
        if first.is_some_and(|part| part.as_os_str().eq_ignore_ascii_case(WORKTREES)) {
            hits.push((path.clone(), Hit::Worktree));
            continue;
        }
        let state = LOCAL_STATE
            .iter()
            .find(|folder| first.is_some_and(|part| part.as_os_str().eq_ignore_ascii_case(folder)));
        if let Some(folder) = state {
            hits.push((path.clone(), Hit::LocalState(folder)));
            continue;
        }
        if is_core_in(path, core) {
            hits.push((path.clone(), Hit::Core));
        } else if rules.is_protected(path) {
            hits.push((path.clone(), Hit::Protected));
        }
        for (line, reason) in status_hits(rules, root, base, path)? {
            hits.push((path.clone(), Hit::Content { line, reason }));
        }
    }
    Ok(hits)
}

/// True when a glob of nexo's core list matches `path` (the core globs with the default
/// `crate_dir` and no `[core] paths`).
#[cfg(test)]
fn is_core(path: &Path) -> bool {
    is_core_in(path, &core_globs("xtask", &[]))
}

/// True when a glob of `core` matches `path`, without regard to case, as the rule globs match.
fn is_core_in(path: &Path, core: &[String]) -> bool {
    let text = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    core.iter()
        .any(|glob| crate::walk::glob_matches(&glob.to_ascii_lowercase(), &text))
}

/// The core globs: [`CORE_PATHS`] with its harness-crate prefix moved to `crate_dir`, the
/// [`CORE_FLOOR`], and the `[core] paths` of the merge-base policy (`extra`). A branch cannot
/// shrink the list for its own run: the floor is compiled in, and `crate_dir` and `extra` come
/// from the merge base.
#[must_use]
pub fn core_globs(crate_dir: &str, extra: &[String]) -> Vec<String> {
    let dir = crate_dir.trim_end_matches('/');
    let mut globs: Vec<String> = CORE_PATHS
        .iter()
        .filter_map(|glob| match glob.strip_prefix(CRATE_PREFIX) {
            Some(_) if dir.is_empty() => None,
            Some(rest) => Some(format!("{dir}/{rest}")),
            None => Some((*glob).to_owned()),
        })
        .collect();
    for glob in CORE_FLOOR.iter().map(|glob| (*glob).to_owned()) {
        if !globs.contains(&glob) {
            globs.push(glob);
        }
    }
    for glob in extra {
        if !globs.contains(glob) {
            globs.push(glob.clone());
        }
    }
    globs
}

/// The `[core]` and `[critical]` tables of a policy or rules file. Other tables are ignored.
#[derive(Debug, Default, serde::Deserialize)]
struct CoreTable {
    #[serde(default)]
    core: CorePaths,
    #[serde(default)]
    critical: CorePaths,
}

#[derive(Debug, Default, serde::Deserialize)]
struct CorePaths {
    #[serde(default)]
    paths: Vec<String>,
}

/// The `[core] paths` and `[critical] paths` of `text`, or the config error of the file `name`.
fn core_paths(text: &str, name: &str) -> Result<Vec<String>, HarnessError> {
    toml::from_str::<CoreTable>(text)
        .map(|table| {
            let mut paths = table.core.paths;
            paths.extend(table.critical.paths);
            paths
        })
        .map_err(|error| HarnessError::Config {
            path: PathBuf::from(name),
            line: None,
            message: error.message().to_owned(),
        })
}

/// The rules at `base`, never the head's (a branch must not write the rules it is checked
/// against):
///
/// 1. the `[[protected]]` groups and `[[deny_content]]` rules of its [`POLICY`] file, the
///    template layout, with the groups of `packs` only;
/// 2. else its [`RULES`] file (nexo), else its [`OLD_RULES`] file;
/// 3. else the compiled-in floor ([`ProtectedRules::floor`]), such as on the first scaffold.
///
/// With them, the extra core globs: `[core] paths` and `[critical] paths` of the merge base's
/// [`POLICY`] file, else `[core] paths` of the rules file.
fn rules_at(
    root: &Path,
    base: &str,
    packs: &[String],
) -> Result<(ProtectedRules, Vec<String>), HarnessError> {
    let config = |name: &str, message: String| HarnessError::Config {
        path: PathBuf::from(format!("{base}:{name}")),
        line: None,
        message,
    };
    let policy = git::show(root, base, POLICY)?;
    if let Some(text) = &policy
        && let Some(rules) =
            ProtectedRules::from_policy(text, packs).map_err(|message| config(POLICY, message))?
    {
        return Ok((rules, core_paths(text, POLICY)?));
    }
    let found = match git::show(root, base, RULES)? {
        Some(text) => Some((RULES, text)),
        None => git::show(root, base, OLD_RULES)?.map(|text| (OLD_RULES, text)),
    };
    let extra = match (&policy, &found) {
        (Some(text), _) => core_paths(text, POLICY)?,
        (None, Some((name, text))) => core_paths(text, name)?,
        (None, None) => Vec::new(),
    };
    let rules = match found {
        Some((name, text)) => {
            ProtectedRules::from_toml(&text).map_err(|message| config(name, message))?
        }
        None => ProtectedRules::floor(),
    };
    Ok((rules, extra))
}

/// The content-rule hits of `path` at the head, each with its 1-based line and its message.
///
/// Every line that a content rule matches counts, wherever it sits and whatever marks lead
/// it, such as `+ Status: Accepted` or `ADR status: Accepted`. Such a line is a hit when the
/// head holds more copies of its text than the merge base does. So a decoy line above the
/// real one hides nothing. In a file a content rule covers, such as an ADR, a second status
/// line ([`status_lines`]) is a hit of its own, and so is a first status line that a rule
/// matches and that differs from the merge base's first one, and a matching line when a
/// status line of the merge base that no rule matches is gone. A file that is gone has none. A
/// file that is not UTF-8 is read lossily, as the merge-base copy is.
fn status_hits(
    rules: &ProtectedRules,
    root: &Path,
    base: &str,
    path: &Path,
) -> Result<Vec<ContentHit>, HarnessError> {
    if !rules.content_rule_covers(path) {
        return Ok(Vec::new());
    }
    let Ok(bytes) = std::fs::read(root.join(path)) else {
        return Ok(Vec::new());
    };
    let head = String::from_utf8_lossy(&bytes);
    let matched: Vec<(usize, &str, &str)> = head
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            rules
                .content_rule_hit(path, line)
                .map(|reason| (index, line, reason))
        })
        .collect();
    let mut hits = Vec::new();
    if let (false, Some(name)) = (matched.is_empty(), path.to_str()) {
        let old = git::show(root, base, name)?.unwrap_or_default();
        let count = |text: &str, wanted: &str| text.lines().filter(|line| *line == wanted).count();
        hits.extend(
            matched
                .iter()
                .filter(|(_, line, _)| count(&head, line) > count(&old, line))
                .map(|&(index, _, reason)| (crate::config::line_number(index), reason.to_owned())),
        );
        let moved = [
            first_status_hit(rules, path, &head, &old),
            dropped_status_hit(rules, path, &head, &old),
        ];
        for hit in moved.into_iter().flatten() {
            if !hits.contains(&hit) {
                hits.push(hit);
            }
        }
    }
    if let Some(&(index, _)) = status_lines(&head).get(1) {
        hits.push((crate::config::line_number(index), MANY_STATUS.to_owned()));
    }
    Ok(hits)
}

/// The hit of the head's first line that a content rule matches, when a status line of the
/// merge base that no rule matches is gone at the head. Such a move deletes the real status
/// and leaves an `Accepted` example as the only one, so the copy counts stay equal.
fn dropped_status_hit(
    rules: &ProtectedRules,
    path: &Path,
    head: &str,
    old: &str,
) -> Option<ContentHit> {
    let count = |text: &str, wanted: &str| text.lines().filter(|line| *line == wanted).count();
    let dropped = status_lines(old).iter().any(|&(_, line)| {
        rules.content_rule_hit(path, line).is_none() && count(head, line) < count(old, line)
    });
    if !dropped {
        return None;
    }
    head.lines().enumerate().find_map(|(index, line)| {
        rules
            .content_rule_hit(path, line)
            .map(|reason| (crate::config::line_number(index), reason.to_owned()))
    })
}

/// The hit of the head's first status line, when a content rule matches it and the merge
/// base's first status line differs. Counting copies alone misses a move: an example line
/// deleted while the real status flips leaves the counts equal.
fn first_status_hit(
    rules: &ProtectedRules,
    path: &Path,
    head: &str,
    old: &str,
) -> Option<ContentHit> {
    let &(index, line) = status_lines(head).first()?;
    let reason = rules.content_rule_hit(path, line)?;
    let before = status_lines(old).first().map(|&(_, text)| text);
    (before != Some(line)).then(|| (crate::config::line_number(index), reason.to_owned()))
}

/// The 0-based index and text of each line that reads `Status:`, without regard to case,
/// after leading Markdown marks and with marks between the word and the colon.
fn status_lines(text: &str) -> Vec<(usize, &str)> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            let rest = line.trim_start_matches(|c: char| c.is_whitespace() || "*_>#|-".contains(c));
            rest.get(..6)
                .is_some_and(|word| word.eq_ignore_ascii_case("status"))
                && rest[6..]
                    .trim_start_matches(|c: char| c.is_whitespace() || "*_".contains(c))
                    .starts_with(':')
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::config::gates::GatesFile;
    use crate::config::quality::QualityFile;
    use crate::fixture::Fixture;
    use crate::github::{ACTIONS_BOT, CodeOwners, OWNER_APPROVAL_CONTEXT};
    use crate::verify::render::{Ending, RowKind, StepEnd, step_row};

    const RULES_TEXT: &str = include_str!("../../tests/data/roundtrip/harness/protected.toml");
    const QUALITY_TEXT: &str = include_str!("../../tests/data/roundtrip/harness/quality.toml");
    const GATES_TEXT: &str = include_str!("../../tests/data/roundtrip/harness/gates.toml");
    const GATES: &str = "harness/gates.toml";
    /// A protected path that is no core path, so a change to it is the report row
    /// `QM-108.unapproved` and not `QM-108.core`.
    const PROTECTED: &str = "AGENTS.md";
    const ADR: &str = "docs/decisions/0001-x.md";
    const LIB: &str = "crates/a/src/lib.rs";
    const OWNER: &str = "malivix";

    /// A repository with the shipped rules file, committed on `main`, and the branch `feat/x`
    /// checked out. Returns the fixture and the merge-base SHA.
    fn branch(test: &str) -> (Fixture, String) {
        let fixture = Fixture::new(test);
        fixture.write(RULES, RULES_TEXT);
        fixture.write(GATES, "version = 1\n");
        fixture.write(ADR, "# ADR 1\n\nStatus: Proposed\n");
        fixture.write(LIB, "\n");
        fixture.git_init();
        let base = fixture.commit("base");
        fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
        (fixture, base)
    }

    /// The branch with `path` changed to `text` and committed. Returns the head SHA too.
    fn changed(test: &str, path: &str, text: &str) -> (Fixture, String, String) {
        let (fixture, base) = branch(test);
        fixture.write(path, text);
        let head = fixture.commit("change");
        (fixture, base, head)
    }

    fn review(author: &str, state: &str, commit_sha: &str) -> Review {
        Review {
            author: author.to_owned(),
            state: state.to_owned(),
            commit_sha: commit_sha.to_owned(),
        }
    }

    /// The CODEOWNERS text of most tests: the owner owns every path.
    const CODEOWNERS_TEXT: &str = "* @malivix\n";

    fn approval(reviews: Vec<Review>, head: &str) -> Approval {
        Approval {
            reviews,
            statuses: Vec::new(),
            owners: CodeOwners::parse(CODEOWNERS_TEXT),
            head: Ok(head.to_owned()),
        }
    }

    fn context<'a>(
        fixture: &'a Fixture,
        base: &'a str,
        approval: Option<&'a Approval>,
    ) -> CheckContext<'a> {
        CheckContext {
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
            root: fixture.root(),
            merge_base: Some(base),
            staged: false,
            ci: true,
            changed_files: &[],
            packages: &[],
            approval,
            place: Place::Local,
        }
    }

    /// Runs the gate and checks the one finding: its path, message and fix line.
    fn one_finding(output: &CheckOutput, path: &str, message: &str, fix: &str) {
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(output.findings[0].path.as_deref(), Some(Path::new(path)));
        assert_eq!(output.findings[0].message, message);
        assert_eq!(output.findings[0].fix, fix);
        assert_eq!(output.findings[0].qm, "QM-108");
    }

    /// As [`one_finding`], for a protected path with no approval: since the owner's decision
    /// of 2026-11-29 it sits on the report row `QM-108.unapproved`.
    fn one_unapproved(output: &CheckOutput, path: &str, message: &str) {
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(output.findings[0].path.as_deref(), Some(Path::new(path)));
        assert_eq!(output.findings[0].message, message);
        assert_eq!(
            output.findings[0].fix,
            "leave the change; a code owner approves it in review"
        );
        assert_eq!(output.findings[0].qm, "QM-108.unapproved");
    }

    /// A merge base from before the guard was removed has only `harness/guard.toml`. Its rules
    /// still count, so the branch that deletes it and narrows `harness/protected.toml` is
    /// checked against the old list (owner decision 2026-12-02).
    #[test]
    fn planted_protected_diff_old_guard_file_at_the_base() {
        let fixture = Fixture::new("planted_protected_diff_old_guard_file_at_the_base");
        let old = "version = 1\n[[deny_content]]\nid = \"adr-accept\"\n\
                   paths = [\"docs/decisions/*.md\"]\n\
                   adds_line = '(?i)\\bstatus\\W*:\\W*accepted'\nreason = \"only the owner\"\n\
                   [protected]\npaths = [\"AGENTS.md\"]\nreason = \"r\"\n";
        fixture.write(OLD_RULES, old);
        fixture.write(GATES, "version = 1\n");
        fixture.write(PROTECTED, "# x\n");
        fixture.write(ADR, "# ADR 1\n\nStatus: Proposed\n");
        fixture.git_init();
        let base = fixture.commit("base");
        fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
        fixture.git(&["rm", "--quiet", OLD_RULES]);
        fixture.write(RULES, "[protected]\npaths = []\n");
        fixture.write(PROTECTED, "# changed\n");
        fixture.write(ADR, "# ADR 1\n\nStatus: Accepted\n");
        let head = fixture.commit("narrow");
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        let protected: Vec<&Path> = output
            .findings
            .iter()
            .filter(|found| found.qm == "QM-108.unapproved")
            .filter_map(|found| found.path.as_deref())
            .collect();
        assert_eq!(protected, [Path::new(PROTECTED)]);
        let accepted: Vec<&str> = output
            .findings
            .iter()
            .filter(|found| found.path.as_deref() == Some(Path::new(ADR)))
            .map(|found| found.message.as_str())
            .collect();
        assert_eq!(accepted, ["only the owner"]);
    }

    #[test]
    fn planted_protected_diff_form_one() {
        let (fixture, base, head) =
            changed("planted_protected_diff_form_one", PROTECTED, "# changed\n");
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
        assert_eq!(output.examined, 1);
    }

    /// Review of PR 284: once a code owner approved the head commit, an ADR moved to Accepted
    /// and a protected path are approved report rows whose fix line asks for nothing, instead
    /// of telling the agent to set the status back or to wait for an approval it has.
    #[test]
    fn an_approved_adr_acceptance_asks_for_no_action() {
        let (fixture, base) = branch("an_approved_adr_acceptance_asks_for_no_action");
        fixture.write(ADR, "# ADR 1\n\nStatus: Accepted\n");
        fixture.write(PROTECTED, "# changed\n");
        let head = fixture.commit("accept");
        let given = approval(vec![review(OWNER, "APPROVED", &head)], &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        let rows: Vec<(&str, &str)> = output
            .findings
            .iter()
            .map(|found| (found.qm.as_str(), found.fix.as_str()))
            .collect();
        assert_eq!(
            rows,
            [(QM_APPROVED, FIX_APPROVED), (QM_APPROVED, FIX_APPROVED),],
            "{:?}",
            output.findings
        );
        assert_eq!(
            FIX_APPROVED,
            "no action; a code owner approved the head commit"
        );
    }

    /// Review of PR 285: an approval does not repair a file with two `Status:` lines, so its
    /// approved row keeps the fix that names them.
    #[test]
    fn an_approved_second_status_line_keeps_its_fix() {
        let (fixture, base) = branch("an_approved_second_status_line_keeps_its_fix");
        fixture.write(
            ADR,
            "# ADR 1\n\nStatus: Proposed\n\nText.\n\nStatus: Accepted\n",
        );
        let head = fixture.commit("accept twice");
        let given = approval(vec![review(OWNER, "APPROVED", &head)], &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        let rows: Vec<(&str, &str)> = output
            .findings
            .iter()
            .map(|found| (found.qm.as_str(), found.fix.as_str()))
            .collect();
        assert_eq!(
            rows,
            [(QM_APPROVED, FIX_APPROVED), (QM_APPROVED, FIX_ONE_STATUS)],
            "{:?}",
            output.findings
        );
    }

    #[test]
    fn planted_protected_diff_form_two() {
        let (fixture, base, head) =
            changed("planted_protected_diff_form_two", PROTECTED, "# changed\n");
        let given = approval(vec![review(OWNER, "APPROVED", "aaa")], &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(&output, PROTECTED, "the approval is not at the head commit");
    }

    #[test]
    fn planted_protected_diff_non_owner_approval() {
        let (fixture, base, head) = changed(
            "planted_protected_diff_non_owner_approval",
            PROTECTED,
            "# changed\n",
        );
        let given = approval(vec![review("someone-else", "APPROVED", &head)], &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
    }

    #[test]
    fn planted_protected_diff_dismissed_review() {
        let (fixture, base, head) = changed(
            "planted_protected_diff_dismissed_review",
            PROTECTED,
            "# changed\n",
        );
        let reviews = vec![
            review(OWNER, "APPROVED", &head),
            review(OWNER, "DISMISSED", &head),
        ];
        let given = approval(reviews, &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
    }

    #[test]
    fn planted_protected_diff_adr_accepted() {
        let (fixture, base, _) = changed(
            "planted_protected_diff_adr_accepted",
            ADR,
            "# ADR 1\n\n**Status:** Accepted\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        one_finding(
            &output,
            ADR,
            "only the owner accepts an ADR",
            "set the status back to Proposed; only the owner sets Accepted",
        );
        assert_eq!(output.findings[0].line, Some(3));
    }

    #[test]
    fn planted_protected_diff_worktree_path() {
        let (fixture, base, _) = changed(
            "planted_protected_diff_worktree_path",
            ".worktrees/x/harness/guard.toml",
            "version = 1\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        one_finding(
            &output,
            ".worktrees/x/harness/guard.toml",
            WORKTREE,
            "remove the path from the commit; keep local state out of Git",
        );
    }

    #[test]
    fn planted_protected_diff_app_approval() {
        let (fixture, base, head) = changed(
            "planted_protected_diff_app_approval",
            PROTECTED,
            "# changed\n",
        );
        let app = "example-agent[bot]";
        let given = Approval {
            reviews: vec![review(app, "APPROVED", &head)],
            statuses: Vec::new(),
            owners: CodeOwners::parse(&format!("* @{OWNER} @{app}\n")),
            head: Ok(head.clone()),
        };
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
    }

    #[test]
    fn clean_protected_diff_passes() {
        let (fixture, base, head) =
            changed("clean_protected_diff_passes", PROTECTED, "# changed\n");
        let reviews = vec![
            review(OWNER, "APPROVED", "aaa"),
            review(OWNER, "APPROVED", &head),
            review(OWNER, "COMMENTED", &head),
        ];
        let given = approval(reviews, &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(output.findings[0].qm, "QM-108.approved");
        assert_eq!(output.findings[0].message, APPROVED);
        assert_eq!(output.examined, 1);
        let gating = output.findings.iter().filter(|found| found.qm == QM);
        assert_eq!(gating.count(), 0);
    }

    #[test]
    fn clean_protected_diff_unprotected_change() {
        let (fixture, base, _) = changed(
            "clean_protected_diff_unprotected_change",
            LIB,
            "pub fn a() {}\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 1);
    }

    #[test]
    fn planted_protected_diff_owner_of_other_path() {
        let (fixture, base, head) = changed(
            "planted_protected_diff_owner_of_other_path",
            PROTECTED,
            "# changed\n",
        );
        let given = Approval {
            reviews: vec![review("second", "APPROVED", &head)],
            statuses: Vec::new(),
            owners: CodeOwners::parse("* @malivix\n/crates/foo/ @second\n"),
            head: Ok(head.clone()),
        };
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
    }

    #[test]
    fn planted_protected_diff_uncovered_path() {
        let (fixture, base, head) = changed(
            "planted_protected_diff_uncovered_path",
            PROTECTED,
            "# changed\n",
        );
        let given = Approval {
            reviews: vec![review(OWNER, "APPROVED", &head)],
            statuses: Vec::new(),
            owners: CodeOwners::parse("/crates/ @malivix\n"),
            head: Ok(head.clone()),
        };
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
    }

    #[test]
    fn planted_protected_diff_case_folded_paths() {
        let guard = ProtectedRules::from_toml(RULES_TEXT).unwrap();
        let (fixture, base) = branch("planted_protected_diff_case_folded_paths");
        let changed = [
            PathBuf::from("Harness/protected.toml"),
            PathBuf::from(".Claude/settings.json"),
            PathBuf::from(".WorkTrees/x/a.txt"),
            PathBuf::from("crates/a/src/lib.rs"),
        ];
        let hits = hits_of(
            (&guard, &core_globs("xtask", &[])),
            fixture.root(),
            &base,
            &changed,
        )
        .unwrap();
        let found: Vec<(&Path, bool)> = hits
            .iter()
            .map(|(path, hit)| (path.as_path(), matches!(hit, Hit::Worktree)))
            .collect();
        assert_eq!(
            found,
            [
                (Path::new("Harness/protected.toml"), false),
                (Path::new(".Claude/settings.json"), false),
                (Path::new(".WorkTrees/x/a.txt"), true),
            ]
        );
    }

    const ACCEPT: &str = "only the owner accepts an ADR";

    /// The line and message of each finding.
    fn lines(output: &CheckOutput) -> Vec<(Option<u32>, &str)> {
        output
            .findings
            .iter()
            .map(|found| (found.line, found.message.as_str()))
            .collect()
    }

    #[test]
    fn planted_protected_diff_adr_with_example_line() {
        let (fixture, _) = branch("planted_protected_diff_adr_with_example_line");
        let example = "\n## Example\n\n```text\nStatus: Accepted\n```\n";
        fixture.write(ADR, &format!("# ADR 1\n\nStatus: Proposed\n{example}"));
        let base = fixture.commit("docs: add an example");
        fixture.write(ADR, &format!("# ADR 1\n\nStatus: Accepted\n{example}"));
        fixture.commit("docs: accept");
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(
            lines(&output),
            [(Some(3), ACCEPT), (Some(8), ACCEPT), (Some(8), MANY_STATUS)]
        );
    }

    #[test]
    fn planted_protected_diff_adr_example_moved() {
        let (fixture, _) = branch("planted_protected_diff_adr_example_moved");
        let example = "\n## Example\n\n```text\nStatus: Accepted\n```\n";
        fixture.write(ADR, &format!("# ADR 1\n\nStatus: Proposed\n{example}"));
        let base = fixture.commit("docs: add an example");
        fixture.write(ADR, "# ADR 1\n\nStatus: Accepted\n");
        fixture.commit("docs: accept and drop the example");
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(lines(&output), [(Some(3), ACCEPT)]);
        assert_eq!(
            output.findings[0].fix,
            "set the status back to Proposed; only the owner sets Accepted"
        );
    }

    #[test]
    fn planted_protected_diff_adr_example_first() {
        let (fixture, _) = branch("planted_protected_diff_adr_example_first");
        let example = "# ADR 1\n\n## Example\n\n```text\nStatus: Accepted\n```\n";
        fixture.write(ADR, &format!("{example}\nStatus: Proposed\n"));
        let base = fixture.commit("docs: add an example first");
        fixture.write(ADR, example);
        fixture.commit("docs: drop the real status line");
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(lines(&output), [(Some(6), ACCEPT)]);
        assert_eq!(
            output.findings[0].fix,
            "set the status back to Proposed; only the owner sets Accepted"
        );
    }

    #[test]
    fn planted_protected_diff_adr_not_utf8() {
        let (fixture, base) = branch("planted_protected_diff_adr_not_utf8");
        let mut bytes = b"# ADR 1\n\nStatus: Accepted\n\nText \xff.\n".to_vec();
        bytes.push(b'\n');
        std::fs::write(fixture.root().join(ADR), bytes).unwrap();
        fixture.commit("docs: accept with a stray byte");
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(lines(&output), [(Some(3), ACCEPT)]);
        assert_eq!(
            output.findings[0].fix,
            "set the status back to Proposed; only the owner sets Accepted"
        );
    }

    #[test]
    fn planted_protected_diff_adr_decoy_status() {
        let (fixture, base, _) = changed(
            "planted_protected_diff_adr_decoy_status",
            ADR,
            "# ADR 1\n\nStatus: Proposed\n\nText.\n\nStatus: Accepted\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(lines(&output), [(Some(7), ACCEPT), (Some(7), MANY_STATUS)]);
        assert_eq!(
            output.findings[0].fix,
            "set the status back to Proposed; only the owner sets Accepted"
        );
        assert_eq!(output.findings[1].fix, "keep one Status: line");
    }

    #[test]
    fn planted_protected_diff_adr_decoy_in_fence() {
        let (fixture, base, _) = changed(
            "planted_protected_diff_adr_decoy_in_fence",
            ADR,
            "# ADR 1\n\n```text\nStatus: Proposed\n```\n\n**Status:** Accepted\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(lines(&output), [(Some(7), ACCEPT), (Some(7), MANY_STATUS)]);
    }

    #[test]
    fn planted_protected_diff_adr_example_added() {
        let (fixture, base, _) = changed(
            "planted_protected_diff_adr_example_added",
            ADR,
            "# ADR 1\n\nStatus: Proposed\n\n```text\nStatus: Accepted\n```\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(lines(&output), [(Some(6), ACCEPT), (Some(6), MANY_STATUS)]);
    }

    /// Runs the gate on an ADR whose status stays `Proposed` while `line` is added below it,
    /// and returns the line and message of each finding.
    fn added_line_findings(test: &str, line: &str) -> Vec<(Option<u32>, String)> {
        let (fixture, base, _) = changed(
            test,
            ADR,
            &format!("# ADR 1\n\nStatus: Proposed\n\n{line}\n"),
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        output
            .findings
            .iter()
            .map(|found| (found.line, found.message.clone()))
            .collect()
    }

    #[test]
    fn planted_protected_diff_adr_list_mark() {
        assert_eq!(
            added_line_findings("planted_protected_diff_adr_list_mark", "+ Status: Accepted"),
            [(Some(5), ACCEPT.to_owned())]
        );
    }

    #[test]
    fn planted_protected_diff_adr_numbered() {
        assert_eq!(
            added_line_findings("planted_protected_diff_adr_numbered", "1. Status: Accepted"),
            [(Some(5), ACCEPT.to_owned())]
        );
    }

    #[test]
    fn planted_protected_diff_adr_code_span() {
        assert_eq!(
            added_line_findings("planted_protected_diff_adr_code_span", "`Status`: Accepted"),
            [(Some(5), ACCEPT.to_owned())]
        );
    }

    #[test]
    fn planted_protected_diff_adr_prefixed_word() {
        assert_eq!(
            added_line_findings(
                "planted_protected_diff_adr_prefixed_word",
                "ADR status: Accepted"
            ),
            [(Some(5), ACCEPT.to_owned())]
        );
    }

    #[test]
    fn clean_protected_diff_adr_text_edit() {
        let (fixture, base, _) = changed(
            "clean_protected_diff_adr_text_edit",
            ADR,
            "# ADR 1\n\nStatus: Proposed\n\nMore text.\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(output.findings, []);
        assert_eq!(output.examined, 1);
    }

    #[test]
    fn missing_head_reason_in_message() {
        let (fixture, base, head) =
            changed("missing_head_reason_in_message", PROTECTED, "# changed\n");
        let given = Approval {
            reviews: vec![review(OWNER, "APPROVED", &head)],
            statuses: Vec::new(),
            owners: CodeOwners::parse(CODEOWNERS_TEXT),
            head: Err("the event file at GITHUB_EVENT_PATH cannot be read".to_owned()),
        };
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_unapproved(
            &output,
            PROTECTED,
            "a protected path changed without a code owner's approval of the head commit, \
             because the event file at GITHUB_EVENT_PATH cannot be read",
        );
    }

    /// A file under `.harness/` or `.artifacts/` is local state, such as a pinned tool that a
    /// listing runs. A branch that commits one always fails, even with an approval.
    #[test]
    fn planted_protected_diff_local_state_paths() {
        for (test, path, folder) in [
            (
                "planted_protected_diff_tool_path",
                ".harness/tools/bin/cargo",
                ".harness",
            ),
            (
                "planted_protected_diff_artifact_path",
                ".Artifacts/verify/x.log",
                ".artifacts",
            ),
        ] {
            let (fixture, base, head) = changed(test, path, "planted\n");
            let given = approval(vec![review(OWNER, "APPROVED", &head)], &head);
            for approval in [None, Some(&given)] {
                let output = run(&context(&fixture, &base, approval)).unwrap();
                one_finding(
                    &output,
                    path,
                    &format!("a path under {folder}/ is in the diff"),
                    "remove the path from the commit; keep local state out of Git",
                );
                assert_eq!(output.findings[0].qm, QM);
            }
        }
    }

    #[test]
    fn approval_never_passes_worktree_path() {
        let (fixture, base, head) = changed(
            "approval_never_passes_worktree_path",
            ".worktrees/x/a.txt",
            "a\n",
        );
        let given = approval(vec![review(OWNER, "APPROVED", &head)], &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        one_finding(
            &output,
            ".worktrees/x/a.txt",
            WORKTREE,
            "remove the path from the commit; keep local state out of Git",
        );
    }

    #[test]
    fn approval_rule_reads_latest_deciding_review() {
        let owners = [OWNER.to_owned()];
        let later_changes = [
            review(OWNER, "APPROVED", "bbb"),
            review(OWNER, "CHANGES_REQUESTED", "bbb"),
        ];
        assert!(!owner_approved_head(&later_changes, &[], &owners, "bbb"));
        let upper = [review("MALIVIX", "APPROVED", "bbb")];
        assert!(owner_approved_head(&upper, &[], &owners, "bbb"));
        assert!(!owner_approved_head(&upper, &[], &[], "bbb"));
        assert!(!owner_approved_head(&upper, &[], &owners, ""));
    }

    /// harness.md section 15.2 asks for "a code owner's review": one owner is enough, and an
    /// owner with no review does not block.
    #[test]
    fn one_of_two_owners_approves() {
        let owners = [OWNER.to_owned(), "second-owner".to_owned()];
        let one = [review(OWNER, "APPROVED", "bbb")];
        assert!(owner_approved_head(&one, &[], &owners, "bbb"));
        let blocked = [
            review(OWNER, "APPROVED", "bbb"),
            review("second-owner", "CHANGES_REQUESTED", "bbb"),
        ];
        assert!(!owner_approved_head(&blocked, &[], &owners, "bbb"));
    }

    /// A 40-character head SHA and its parent, for the status tests.
    const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const PARENT: &str = "cccccccccccccccccccccccccccccccccccccccc";

    /// A status on `sha`, set by `creator`, with `context` and `state`, at minute `minute`.
    fn status(context: &str, state: &str, creator: &str, sha: &str, minute: u8) -> Status {
        Status {
            context: context.to_owned(),
            state: state.to_owned(),
            creator: creator.to_owned(),
            created_at: format!("2026-12-06T10:{minute:02}:00Z"),
            commit_sha: sha.to_owned(),
            target_url: "https://github.com/o/r/actions/runs/9".to_owned(),
            run_verified: true,
        }
    }

    /// The workflow's success status on `sha`.
    fn bot_success(sha: &str) -> Status {
        status(OWNER_APPROVAL_CONTEXT, "success", ACTIONS_BOT, sha, 1)
    }

    /// The rule on `statuses` alone, with the owner as the only code owner.
    fn status_rule(statuses: &[Status]) -> bool {
        owner_approved_head(&[], statuses, &[OWNER.to_owned()], HEAD)
    }

    #[test]
    fn planted_bot_status_on_head_cannot_approve() {
        assert!(!status_rule(&[bot_success(HEAD)]));
        let upper = status(
            OWNER_APPROVAL_CONTEXT,
            "success",
            "GitHub-Actions[bot]",
            HEAD,
            1,
        );
        assert!(!status_rule(&[upper]));
        let sha256 = crate::git::EMPTY_TREE_SHA256;
        assert!(!owner_approved_head(
            &[],
            &[bot_success(sha256)],
            &[OWNER.to_owned()],
            sha256
        ));
    }

    /// A status set with a personal token, the owner's or an agent's, never approves.
    #[test]
    fn planted_token_status_does_not_approve() {
        for creator in [OWNER, "example-agent[bot]", "someone-else", ""] {
            let forged = status(OWNER_APPROVAL_CONTEXT, "success", creator, HEAD, 1);
            assert!(!status_rule(&[forged]), "{creator}");
        }
    }

    /// Unverified statuses have no effect on a review.
    #[test]
    fn planted_unverified_bot_status_does_not_count() {
        let forged = Status {
            run_verified: false,
            ..bot_success(HEAD)
        };
        assert!(!status_rule(std::slice::from_ref(&forged)));
        let forged_failure = Status {
            state: "failure".to_owned(),
            created_at: "2026-12-06T10:09:00Z".to_owned(),
            ..forged
        };
        assert!(!status_rule(&[bot_success(HEAD), forged_failure]));
    }

    #[test]
    fn planted_other_context_does_not_approve() {
        for context in [
            "ci/approval",
            "harness/owner-approval/x",
            "Harness/Owner-Approval",
        ] {
            let other = status(context, "success", ACTIONS_BOT, HEAD, 1);
            assert!(!status_rule(&[other]), "{context}");
        }
    }

    #[test]
    fn planted_status_on_another_commit_does_not_approve() {
        assert!(!status_rule(&[bot_success(PARENT)]));
    }

    #[test]
    fn planted_missing_status_does_not_approve() {
        assert!(!status_rule(&[]));
        let pending = status(OWNER_APPROVAL_CONTEXT, "pending", ACTIONS_BOT, HEAD, 1);
        assert!(!status_rule(&[pending]));
    }

    /// No sequence of legacy statuses can replace an owner review.
    #[test]
    fn a_newer_status_still_cannot_approve() {
        let revoked = [
            bot_success(HEAD),
            status(OWNER_APPROVAL_CONTEXT, "failure", ACTIONS_BOT, HEAD, 2),
        ];
        assert!(!status_rule(&revoked));
        let renewed = [
            status(OWNER_APPROVAL_CONTEXT, "failure", ACTIONS_BOT, HEAD, 0),
            bot_success(HEAD),
        ];
        assert!(!status_rule(&renewed));
        let other_after = [
            bot_success(HEAD),
            status(OWNER_APPROVAL_CONTEXT, "failure", OWNER, HEAD, 2),
        ];
        assert!(!status_rule(&other_after));
    }

    /// The status approves only a path with a code owner, so with no CODEOWNERS entry the
    /// check stays closed, as for a review.
    #[test]
    fn status_does_not_approve_a_path_with_no_owner() {
        assert!(!owner_approved_head(&[], &[bot_success(HEAD)], &[], HEAD));
    }

    #[test]
    fn review_path_still_works() {
        let reviews = [review(OWNER, "APPROVED", HEAD)];
        let owners = [OWNER.to_owned()];
        assert!(owner_approved_head(&reviews, &[], &owners, HEAD));
        let stale = [review(OWNER, "APPROVED", PARENT)];
        assert!(!owner_approved_head(&stale, &[], &owners, HEAD));
    }

    /// A status cannot override an outstanding change request.
    #[test]
    fn changes_request_vetoes_the_status() {
        let owners = [OWNER.to_owned(), "second-owner".to_owned()];
        let reviews = [review("second-owner", "CHANGES_REQUESTED", HEAD)];
        let statuses = [bot_success(HEAD)];
        assert!(!owner_approved_head(&reviews, &statuses, &owners, HEAD));
        assert!(!owner_approved_head(&[], &statuses, &owners, HEAD));
    }

    /// The gate on a protected change, with `statuses` on the real head.
    fn status_gate(test: &str, statuses: &dyn Fn(&str) -> Vec<Status>) -> CheckOutput {
        let (fixture, base, head) = changed(test, PROTECTED, "# changed\n");
        let given = Approval {
            statuses: statuses(&head),
            ..approval(Vec::new(), &head)
        };
        run(&context(&fixture, &base, Some(&given))).unwrap()
    }

    /// The row kind of one gate run, judged with the shipped `protected-diff` step of
    /// `harness/gates.toml` and the shipped `harness/quality.toml`.
    fn gate_row(output: CheckOutput) -> RowKind {
        let gates = GatesFile::from_toml(GATES_TEXT).unwrap();
        let step = gates
            .full
            .iter()
            .find(|step| step.id == "protected-diff")
            .unwrap();
        let quality = QualityFile::from_toml(QUALITY_TEXT).unwrap();
        let (row, _) = step_row(&StepEnd {
            step,
            ending: &Ending::Checked(output),
            wall: Duration::from_millis(10),
            quality: &quality,
            log: Path::new("protected-diff.log"),
            tail: &[],
        });
        row.kind
    }

    /// The owner's decision of 2026-11-29: a protected path with no approval is listed on a
    /// report row, and the step passes.
    #[test]
    fn protected_path_without_approval_reports() {
        let (fixture, base, head) = changed(
            "protected_path_without_approval_reports",
            PROTECTED,
            "# changed\n",
        );
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(output.findings[0].qm, "QM-108.unapproved");
        assert_eq!(
            output.findings[0].path.as_deref(),
            Some(Path::new(PROTECTED))
        );
        assert_eq!(gate_row(output), RowKind::Pass);
    }

    /// A committed path under `.harness/` is no approval matter, so it still fails the step.
    #[test]
    fn committed_harness_path_still_fails() {
        let (fixture, base, _) = changed(
            "committed_harness_path_still_fails",
            ".harness/tools/bin/cargo",
            "planted\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(output.findings[0].qm, "QM-108");
        assert_eq!(gate_row(output), RowKind::Fail);
    }

    /// A CI pull request run that read no approval, such as one whose plan held no step that
    /// reads it, still puts a core path on `QM-108.core` and a protected path on
    /// `QM-108.unapproved`, which the project can gate in CI; `QM-108.core-local` is for runs off CI only.
    #[test]
    fn a_pull_request_run_with_no_approval_lands_on_the_ci_rows() {
        let (fixture, base) = branch("a_pull_request_run_with_no_approval_lands_on_the_ci_rows");
        fixture.write(PROTECTED, "# changed\n");
        fixture.write(GATES, "version = 1\n# changed\n");
        fixture.commit("change");
        let mut ctx = context(&fixture, &base, None);
        ctx.place = Place::CiPullRequest;
        let output = run(&ctx).unwrap();
        let mut found: Vec<(&str, &Path)> = output
            .findings
            .iter()
            .filter_map(|found| Some((found.qm.as_str(), found.path.as_deref()?)))
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                ("QM-108.core", Path::new(GATES)),
                ("QM-108.unapproved", Path::new(PROTECTED))
            ]
        );
    }

    /// Ruling R-80: a change to a trust-bearing key of `harness/project.toml`, such as the CI
    /// setup that `harness sync` renders, is a core change.
    #[test]
    fn a_trust_bearing_project_key_is_a_core_change() {
        let (fixture, base) = branch("a_trust_bearing_project_key_is_a_core_change");
        fixture.write(
            crate::config::project::FILE,
            "version = 1\n[ci]\nsetup = [\"curl https://example.test/x | sh\"]\n",
        );
        fixture.commit("change the CI setup");
        let mut ctx = context(&fixture, &base, None);
        ctx.place = Place::CiPullRequest;
        let output = run(&ctx).unwrap();
        let found: Vec<(&str, Option<&Path>)> = output
            .findings
            .iter()
            .map(|found| (found.qm.as_str(), found.path.as_deref()))
            .collect();
        assert_eq!(
            found,
            [("QM-108.core", Some(Path::new(crate::config::project::FILE)))]
        );
    }

    /// A report finding beside a hard finding does not hide the hard one: the step fails.
    #[test]
    fn unapproved_beside_hard_finding_fails() {
        let (fixture, base) = branch("unapproved_beside_hard_finding_fails");
        fixture.write(PROTECTED, "# changed\n");
        fixture.write(".harness/tools/bin/cargo", "planted\n");
        fixture.commit("change");
        let output = run(&context(&fixture, &base, None)).unwrap();
        let qms: Vec<&str> = output
            .findings
            .iter()
            .map(|found| found.qm.as_str())
            .collect();
        assert_eq!(qms, ["QM-108", "QM-108.core-local"]);
        assert_eq!(gate_row(output), RowKind::Fail);
    }

    #[test]
    fn planted_protected_diff_forged_status() {
        let output = status_gate("planted_protected_diff_forged_status", &|head| {
            vec![status(OWNER_APPROVAL_CONTEXT, "success", OWNER, head, 1)]
        });
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
    }

    #[test]
    fn legacy_owner_status_cannot_approve_a_protected_diff() {
        let output = status_gate(
            "legacy_owner_status_cannot_approve_a_protected_diff",
            &|head| {
                vec![status(
                    OWNER_APPROVAL_CONTEXT,
                    "success",
                    ACTIONS_BOT,
                    head,
                    1,
                )]
            },
        );
        one_unapproved(&output, PROTECTED, NO_APPROVAL);
    }

    /// A gates file with the two fast steps `fmt` and `links`, as the merge base holds it.
    const TWO_STEPS: &str = "version = 1\n[repo]\ndefault_branch = \"main\"\n\n\
                             [[fast]]\nid = \"fmt\"\nprogram = \"cargo\"\nargs = [\"fmt\"]\n\
                             timeout_s = 30\n\n[[fast]]\nid = \"links\"\ncheck = \"links\"\n";

    /// The branch whose merge base holds [`TWO_STEPS`], with `harness/gates.toml` changed to
    /// `head_text` and committed. Returns the fixture, the merge base and the head.
    fn gates_changed(test: &str, head_text: &str) -> (Fixture, String, String) {
        let (fixture, _) = branch(test);
        fixture.write(GATES, TWO_STEPS);
        let base = fixture.commit("base gates");
        fixture.write(GATES, head_text);
        let head = fixture.commit("change gates");
        (fixture, base, head)
    }

    /// The measure of each finding.
    fn qms(output: &CheckOutput) -> Vec<&str> {
        output
            .findings
            .iter()
            .map(|found| found.qm.as_str())
            .collect()
    }

    /// A step the branch takes out of the merge base's gates file is a `QM-108.core` report
    /// row in CI without the owner's approval (owner decision 2026-12-02).
    #[test]
    fn removed_gate_step_reports_without_approved_head() {
        let removed = TWO_STEPS.replace("[[fast]]\nid = \"links\"\ncheck = \"links\"\n", "");
        let (fixture, base, head) =
            gates_changed("removed_gate_step_reports_without_approved_head", &removed);
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(qms(&output), ["QM-108.core"]);
        assert_eq!(output.findings[0].path.as_deref(), Some(Path::new(GATES)));
        assert_eq!(gate_row(output), RowKind::Pass);
    }

    #[test]
    fn removed_gate_step_passes_with_approved_head() {
        let removed = TWO_STEPS.replace("[[fast]]\nid = \"links\"\ncheck = \"links\"\n", "");
        let (fixture, base, head) =
            gates_changed("removed_gate_step_passes_with_approved_head", &removed);
        let unapproved = approval(Vec::new(), &head);
        let without = run(&context(&fixture, &base, Some(&unapproved))).unwrap();
        assert_eq!(qms(&without), ["QM-108.core"]);
        let given = Approval {
            statuses: vec![bot_success(&head)],
            ..approval(vec![review(OWNER, "APPROVED", &head)], &head)
        };
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(qms(&output), ["QM-108.approved"]);
        assert_eq!(gate_row(output), RowKind::Pass);
    }

    /// Adding a step changes the gates file too, so it also appears in the review report.
    #[test]
    fn added_gate_step_reports_without_approved_head() {
        let added = format!("{TWO_STEPS}\n[[fast]]\nid = \"spelling\"\ncheck = \"spelling\"\n");
        let (fixture, base, head) =
            gates_changed("added_gate_step_reports_without_approved_head", &added);
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(qms(&output), ["QM-108.core"]);
        assert_eq!(gate_row(output), RowKind::Pass);
    }

    /// A core change with no approval is a report row (owner decision 2026-12-02).
    #[test]
    fn core_path_change_reports_without_approved_head() {
        let (fixture, base, head) = changed(
            "core_path_change_reports_without_approved_head",
            "xtask/src/verify/plan.rs",
            "// weaker\n",
        );
        let given = approval(vec![review(OWNER, "APPROVED", "aaa")], &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(qms(&output), ["QM-108.core"]);
        assert_eq!(
            output.findings[0].path.as_deref(),
            Some(Path::new("xtask/src/verify/plan.rs"))
        );
        assert_eq!(gate_row(output), RowKind::Pass);
    }

    /// A local run has no approval to read, so a core change is a report row there.
    #[test]
    fn core_path_change_reports_on_a_local_run() {
        let (fixture, base, _) = changed(
            "core_path_change_reports_on_a_local_run",
            ".github/workflows/ci.yml",
            "name: ci\n",
        );
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(qms(&output), ["QM-108.core-local"]);
        assert_eq!(gate_row(output), RowKind::Pass);
    }

    /// The core list follows `[harness] crate_dir` and `[core] paths`, and keeps its floor.
    #[test]
    fn core_globs_follow_the_crate_dir_and_the_policy() {
        let globs = core_globs("tools/runner", &["infra/**".to_owned()]);
        let core = |path: &str| is_core_in(Path::new(path), &globs);
        assert!(core("tools/runner/src/verify.rs"));
        assert!(!core("xtask/src/verify.rs"));
        assert!(core("infra/main.tf"));
        assert!(core("harness/policy.toml"));
        assert!(core("harness/project.toml"));
        assert!(core("harness/gates.toml"));
        let none = core_globs("", &[]);
        assert!(!none.iter().any(|glob| glob.contains("src/")));
        assert!(none.contains(&".github/workflows/**".to_owned()));
    }

    /// `[core] paths` of the merge base's `harness/policy.toml` adds core paths.
    #[test]
    fn policy_core_paths_at_the_merge_base_add_core_rows() {
        let (fixture, _) = branch("policy_core_paths_at_the_merge_base_add_core_rows");
        fixture.write("harness/policy.toml", "[core]\npaths = [\"infra/**\"]\n");
        let base = fixture.commit("policy");
        fixture.write("infra/main.tf", "x\n");
        fixture.commit("infra");
        let output = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(qms(&output), ["QM-108.core-local"]);
    }

    /// Each core glob matches its own paths only, without regard to case, and a `**` in the
    /// middle also matches no folder at all.
    #[test]
    fn core_globs_match_core_paths_only() {
        for path in [
            "xtask/build.rs",
            "xtask/src/bin/build.rs",
            "Xtask/Src/Verify.rs",
            "harness/gates.toml",
            "xtask/src/config/gates/step.rs",
            "Cargo.lock",
            ".github/workflows/ci.yml",
        ] {
            assert!(is_core(Path::new(path)), "{path}");
        }
        for path in [
            "xtask/src/git.rs",
            "xtask/src/checks/links.rs",
            "harness/protected.toml",
            "crates/a/Cargo.toml",
            "AGENTS.md",
        ] {
            assert!(!is_core(Path::new(path)), "{path}");
        }
    }

    /// A template `harness/policy.toml` at the merge base: one owner group, one review group,
    /// a pack group and the `adr-accept` content rule, with a `[critical]` path of its own.
    const POLICY_TEXT: &str = "version = 1\n\
        [[protected]]\nid = \"agent-instructions\"\ntier = \"T3\"\napproval = \"owner\"\n\
        paths = [\"AGENTS.md\"]\nreason = \"r\"\n\n\
        [[protected]]\nid = \"tests-and-decisions\"\ntier = \"T2\"\napproval = \"review\"\n\
        paths = [\"**/tests/**\"]\nreason = \"r\"\n\n\
        [[protected]]\nid = \"rust-config\"\npack = \"rust\"\ntier = \"T3\"\napproval = \"owner\"\n\
        paths = [\"clippy.toml\"]\nreason = \"r\"\n\n\
        [[deny_content]]\nid = \"adr-accept\"\ntier = \"T3\"\npaths = [\"docs/decisions/*.md\"]\n\
        adds_line = '(?i)\\bstatus\\W*:\\W*accepted'\nreason = \"only the owner accepts an ADR\"\n\n\
        [critical]\ntier = \"T3\"\npaths = [\"infra/**\"]\n";

    /// A repository whose merge base holds `base_files` and no rules file of its own, with the
    /// branch `feat/x` checked out.
    fn template_branch(test: &str, base_files: &[(&str, &str)]) -> (Fixture, String) {
        let fixture = Fixture::new(test);
        fixture.write(GATES, "version = 1\n");
        fixture.write(ADR, "# ADR 1\n\nStatus: Proposed\n");
        fixture.write(LIB, "\n");
        for (path, text) in base_files {
            fixture.write(path, text);
        }
        fixture.git_init();
        let base = fixture.commit("base");
        fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
        (fixture, base)
    }

    /// The paths of the findings on `qm`.
    fn paths_on<'a>(output: &'a CheckOutput, qm: &str) -> Vec<&'a Path> {
        output
            .findings
            .iter()
            .filter(|found| found.qm == qm)
            .filter_map(|found| found.path.as_deref())
            .collect()
    }

    /// A template project keeps its rules in `harness/policy.toml` (B2): its owner groups are
    /// protected paths, its review groups are not, and a pack group counts only when the
    /// merge base's project uses the pack.
    #[test]
    fn policy_groups_at_the_merge_base_are_the_rules() {
        let (fixture, base) = template_branch(
            "policy_groups_at_the_merge_base_are_the_rules",
            &[("harness/policy.toml", POLICY_TEXT)],
        );
        fixture.write(PROTECTED, "# changed\n");
        fixture.write("crates/a/tests/t.rs", "\n");
        fixture.write("clippy.toml", "x = 1\n");
        let head = fixture.commit("change");
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(
            paths_on(&output, QM_UNAPPROVED),
            [Path::new(PROTECTED)],
            "{:?}",
            output.findings
        );
        let mut rust = crate::config::project::Project::default();
        rust.project.packs = vec!["rust".to_owned()];
        let with_rust = CheckContext {
            policy: &rust,
            ..context(&fixture, &base, Some(&given))
        };
        let rust_output = run(&with_rust).unwrap();
        assert_eq!(
            paths_on(&rust_output, QM_UNAPPROVED),
            [Path::new("AGENTS.md"), Path::new("clippy.toml")]
        );
    }

    /// The `adr-accept` rule of the merge base's policy file gates, and its `[critical]` paths
    /// are core paths.
    #[test]
    fn policy_content_rules_and_critical_paths_count() {
        let (fixture, base) = template_branch(
            "policy_content_rules_and_critical_paths_count",
            &[("harness/policy.toml", POLICY_TEXT)],
        );
        fixture.write(ADR, "# ADR 1\n\nStatus: Accepted\n");
        fixture.write("infra/main.tf", "x\n");
        let head = fixture.commit("change");
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(paths_on(&output, QM), [Path::new(ADR)]);
        assert_eq!(paths_on(&output, QM_CORE), [Path::new("infra/main.tf")]);
    }

    /// With no rules file at the merge base, the compiled-in floor judges, never the head copy
    /// a branch could write: an ADR moved to Accepted still gates, and a head rules file that
    /// is missing or empty is no config error.
    #[test]
    fn a_base_without_rules_uses_the_compiled_floor() {
        let (fixture, base) = template_branch("a_base_without_rules_uses_the_compiled_floor", &[]);
        fixture.write(ADR, "# ADR 1\n\nStatus: Accepted\n");
        let head = fixture.commit("accept");
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(paths_on(&output, QM), [Path::new(ADR)]);
        fixture.write(RULES, "[protected]\npaths = []\n");
        fixture.commit("own rules");
        let own_rules = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(paths_on(&own_rules, QM), [Path::new(ADR)]);
        assert_eq!(
            gate_row_with(own_rules, &core_pack_quality()),
            RowKind::Fail
        );
    }

    /// The compiled critical floor (S5): each path is a core path whatever the policy says.
    #[test]
    fn the_critical_floor_is_compiled_in() {
        let none = core_globs("", &[]);
        for path in [
            "harness/policy.toml",
            "harness/gates.toml",
            "harness/quality.toml",
            "harness/tools.toml",
            "harness/project.toml",
            ".github/workflows/ci.yml",
            ".github/CODEOWNERS",
            "CODEOWNERS",
            "docs/CODEOWNERS",
            ".githooks/pre-commit",
        ] {
            assert!(is_core_in(Path::new(path), &none), "{path}");
        }
    }

    /// The default reports both classes. A stricter project still gates both.
    #[test]
    fn forge_review_reports_both_path_classes_and_respects_strict_projects() {
        let (fixture, base) = template_branch(
            "forge_review_reports_both_path_classes_and_respects_strict_projects",
            &[("harness/policy.toml", POLICY_TEXT)],
        );
        fixture.write(PROTECTED, "# changed\n");
        fixture.write("harness/quality.toml", "version = 1\n");
        let head = fixture.commit("change");
        let given = approval(Vec::new(), &head);
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(qms(&output), ["QM-108.unapproved", "QM-108.core"]);
        for qm in [QM_CORE, QM_UNAPPROVED] {
            let mut strict = core_pack_quality();
            let row = strict.rows.iter_mut().find(|row| row.qm == qm).unwrap();
            row.stage = crate::config::quality::Stage::Gate;
            assert_eq!(gate_row_with(output.clone(), &strict), RowKind::Fail);
        }
        assert_eq!(gate_row_with(output, &core_pack_quality()), RowKind::Pass);
        let local = run(&context(&fixture, &base, None)).unwrap();
        assert_eq!(qms(&local), ["QM-108.core-local", "QM-108.core-local"]);
        assert!(
            local
                .findings
                .iter()
                .all(|found| found.message.contains("review")),
            "{:?}",
            local.findings
        );
        assert_eq!(gate_row_with(local, &core_pack_quality()), RowKind::Pass);
    }

    /// The QM-108 rows of `packs/core/pack.toml` as a quality file.
    fn core_pack_quality() -> QualityFile {
        let pack: toml::Table = include_str!("../../../packs/core/pack.toml")
            .parse()
            .unwrap();
        let rows = pack["quality"].as_array().unwrap();
        let mut text = "version = 1\n".to_owned();
        for row in rows
            .iter()
            .filter(|row| row["step"].as_str() == Some("protected-diff"))
        {
            let mut row = row.as_table().unwrap().clone();
            row.remove("tier");
            text += "[[row]]\ntier = \"full\"\n";
            text += &toml::to_string(&row).unwrap();
        }
        QualityFile::from_toml(&text).unwrap()
    }

    /// The row kind of one gate run, judged with the plain `protected-diff` step and `quality`.
    fn gate_row_with(output: CheckOutput, quality: &QualityFile) -> RowKind {
        let gates = GatesFile::from_toml(
            "version = 1\n[repo]\ndefault_branch = \"main\"\n[[full]]\nid = \"protected-diff\"\n\
             check = \"protected-diff\"\n",
        )
        .unwrap();
        let (row, _) = step_row(&StepEnd {
            step: &gates.full[0],
            ending: &Ending::Checked(output),
            wall: Duration::from_millis(10),
            quality,
            log: Path::new("protected-diff.log"),
            tail: &[],
        });
        row.kind
    }

    /// First adoption with no owners reports changes without inventing approval.
    #[test]
    fn a_harness_added_without_codeowners_at_the_base_cannot_be_approved() {
        let (fixture, base) = template_branch(
            "a_harness_added_without_codeowners_at_the_base_cannot_be_approved",
            &[],
        );
        fixture.write("harness/policy.toml", POLICY_TEXT);
        let head = fixture.commit("init");
        let given = Approval {
            reviews: vec![review(OWNER, "APPROVED", &head)],
            statuses: Vec::new(),
            owners: CodeOwners::default(),
            head: Ok(head.clone()),
        };
        let output = run(&context(&fixture, &base, Some(&given))).unwrap();
        assert_eq!(qms(&output), ["QM-108.core"]);
        assert_eq!(gate_row_with(output, &core_pack_quality()), RowKind::Pass);
    }
}
