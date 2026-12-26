//! `commits` (QM-91): the message rules for each commit from the merge base to the head.
//! On a CI pull request run the head is the checked pull request head, not GitHub's test merge.
//!
//! `examined` is the count of those commits. Each commit gets:
//!
//! - a merge commit (two parents or more) is one finding, under QM-91 for the proposed commits,
//!   unless it merges only the default branch: it has two parents and the merge base holds the
//!   second. Git writes the message of such a merge, so its header is free. Its trailer rule for
//!   harness paths covers only the paths that the merge changed by hand;
//! - the findings of [`commit_message::check`];
//! - one finding when a `docs` or `chore` commit changes a file under `crates/*/src`
//!   (GIT-04). The type table of GIT-01 holds no other type-to-path rule, so this is the only
//!   one checked.
//!
//! - one finding when the commit changes a harness path (`[commits] harness_change_globs`:
//!   `harness/`, `packs/`, `runner/`, `.agents/`, `template/`) and has no `Harness-change:`
//!   trailer (ruling R-11), on the gate row QM-91, not the report row of the other trailer
//!   rules. The value names a rule ID or a file; it has no word floor. The
//!   policy comes from the merge-base copy of `harness/project.toml`, so a branch cannot turn
//!   the rule off for itself.
//!
//! The message of a finding starts with the short SHA of its commit.

use std::path::Path;

use crate::checks::{CheckContext, CheckOutput};
use crate::commit_message;
use crate::config::project::Commits;
use crate::exit::HarnessError;
use crate::git::{self, Commit};
use crate::record::Finding;
use crate::trailers;

/// The fix line of a merge commit.
pub const FIX_MERGE: &str = "rebase the branch, or merge only the default branch into it";

/// Runs the check.
///
/// # Errors
///
/// Returns the error of git.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let Some(base) = ctx.merge_base else {
        return Ok(CheckOutput::default());
    };
    let tip = verified_head(ctx).unwrap_or("HEAD");
    let commits = git::commits_to(ctx.root, base, tip)?;
    let mut output = CheckOutput {
        examined: u64::try_from(commits.len()).unwrap_or(u64::MAX),
        findings: Vec::new(),
        ..CheckOutput::default()
    };
    for commit in &commits {
        // The files of a merge are empty, so its own edits take their place.
        let updated = match commit.parents.as_slice() {
            [_, merged] if git::is_ancestor(ctx.root, merged, base)? => {
                Some(git::merge_edits(ctx.root, &commit.sha)?)
            }
            _ => None,
        };
        output.findings.extend(commit_findings(
            commit,
            updated.as_deref(),
            &ctx.policy.commits,
        ));
    }
    Ok(output)
}

/// The pull request head of a CI run, when `verify --ci` checked it against the event file.
/// On a pull request, `HEAD` is then GitHub's test merge of that head into the default branch,
/// which is no branch commit, so the range ends at the head. Without a checked head the range
/// ends at `HEAD`, and a merge there is a finding.
fn verified_head<'a>(ctx: &CheckContext<'a>) -> Option<&'a str> {
    ctx.approval?.head.as_deref().ok()
}

/// The findings of one commit, each with the short SHA in its message. For a merge of the
/// default branch, `updated` holds the paths it changed by hand.
fn commit_findings(
    commit: &Commit,
    updated: Option<&[std::path::PathBuf]>,
    policy: &Commits,
) -> Vec<Finding> {
    let short: String = commit.sha.chars().take(7).collect();
    let mut found = if let Some(edits) = updated {
        harness_change(&commit.message, edits, policy)
            .into_iter()
            .collect()
    } else if commit.parents.len() > 1 {
        vec![merge(commit)]
    } else {
        let mut found = commit_message::check_with(&commit.message, policy);
        found.extend(type_against_paths(commit, policy));
        found.extend(harness_change(&commit.message, &commit.files, policy));
        found
    };
    for finding in &mut found {
        finding.message = format!("commit {short}: {}", finding.message);
    }
    found
}

fn merge(commit: &Commit) -> Finding {
    Finding {
        qm: commit_message::QM.to_owned(),
        path: None,
        line: None,
        value: None,
        limit: None,
        message: format!("a merge commit with {} parents", commit.parents.len()),
        fix: FIX_MERGE.to_owned(),
    }
}

/// The finding for a commit of a `[commits] non_code_types` type (`docs`, `chore`) that
/// changes a file of `[commits] code_globs` (`crates/*/src/**`).
fn type_against_paths(commit: &Commit, policy: &Commits) -> Option<Finding> {
    let kind = commit_message::commit_type_with(&commit.message, policy)?;
    if !policy.non_code_types.iter().any(|known| known == kind) {
        return None;
    }
    let file = commit
        .files
        .iter()
        .find(|path| in_code(path, &policy.code_globs))?;
    let fix = format!(
        "use a code type; {} never change {}",
        policy.non_code_types.join(" and "),
        policy.code_globs.join(", ")
    );
    Some(Finding {
        qm: commit_message::QM.to_owned(),
        path: Some(file.clone()),
        line: None,
        value: None,
        limit: None,
        message: format!("a {kind} commit changes {}", file.display()),
        fix,
    })
}

/// The finding for a commit with the message `message` that changes `files`, one of them a
/// harness path, and has no `Harness-change:` trailer with a value. The `commit-msg` hook calls
/// [`harness_change_for_new_commit`] with the staged paths, so the hook and this check cannot
/// disagree on the message; only the fix differs.
pub(crate) fn harness_change(
    message: &str,
    files: &[std::path::PathBuf],
    policy: &Commits,
) -> Option<Finding> {
    let key = &policy.harness_change_trailer;
    let file = files
        .iter()
        .find(|path| in_code(path, &policy.harness_change_globs))?;
    let has = trailers::find(message, key)
        .iter()
        .any(|value| !value.trim().is_empty());
    (!has).then(|| Finding {
        qm: commit_message::QM.to_owned(),
        path: Some(file.clone()),
        line: None,
        value: None,
        limit: None,
        message: format!(
            "the commit changes the harness path {} and has no {key}: trailer",
            file.display()
        ),
        fix: format!(
            "add a `{key}: <rule ID or file>` trailer (ruling R-11), for example \
             `git commit --amend --trailer '{key}: {}'`",
            file.display()
        ),
    })
}

/// [`harness_change`] for the `commit-msg` hook: the same finding, with a fix for a commit that
/// does not exist yet. `--amend` there would fold the staged change into `HEAD`.
pub(crate) fn harness_change_for_new_commit(
    message: &str,
    files: &[std::path::PathBuf],
    policy: &Commits,
) -> Option<Finding> {
    let mut finding = harness_change(message, files, policy)?;
    finding.fix = new_commit_fix(&policy.harness_change_trailer, finding.path.as_deref());
    Some(finding)
}

/// The fix text for a commit that does not exist yet. The path only fills the example; a finding
/// without one keeps its fix and names `<file>`.
fn new_commit_fix(key: &str, file: Option<&Path>) -> String {
    let file = file.map_or_else(|| "<file>".to_owned(), |path| path.display().to_string());
    format!(
        "add a `{key}: <rule ID or file>` trailer (ruling R-11) and commit again: repeat your \
         `git commit` command with `--trailer '{key}: {file}'`"
    )
}

/// True when `path` matches one of `globs`.
fn in_code(path: &Path, globs: &[String]) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    globs
        .iter()
        .any(|glob| crate::walk::glob_matches(glob, &text))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::checks::Approval;
    use crate::fixture::Fixture;
    use crate::github::CodeOwners;

    const FILE: &str = "crates/a/src/lib.rs";

    /// A repository with one commit on `main` and the branch `feat/x` checked out. Returns the
    /// fixture and the merge-base SHA.
    fn branch(test: &str) -> (Fixture, String) {
        let fixture = Fixture::new(test);
        fixture.write("README.md", "base\n");
        fixture.git_init();
        let base = fixture.commit("chore: start");
        fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
        (fixture, base)
    }

    fn check(fixture: &Fixture, base: &str) -> CheckOutput {
        run(&CheckContext {
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
            root: fixture.root(),
            merge_base: Some(base),
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        })
        .unwrap()
    }

    /// The fix lines of every finding of one branch commit with `message`.
    fn fixes_of(test: &str, message: &str) -> Vec<String> {
        let (fixture, base) = branch(test);
        fixture.write("a.txt", "a\n");
        fixture.commit(message);
        let output = check(&fixture, &base);
        assert_eq!(output.examined, 1);
        output.findings.into_iter().map(|found| found.fix).collect()
    }

    fn with_trailer(trailer: &str) -> String {
        format!("feat(x): add y\n\nWhy y is needed.\n\n{trailer}\n")
    }

    #[test]
    fn planted_commits_form_one() {
        assert_eq!(
            fixes_of("planted_commits_form_one", "added stuff"),
            [
                "write the header as type(scope): summary; types: feat, fix, chore, docs, refactor, test, perf, ci, build, style, revert"
            ]
        );
    }

    #[test]
    fn planted_commits_form_two() {
        assert_eq!(
            fixes_of("planted_commits_form_two", "Feat: add x"),
            [
                "write the header as type(scope): summary; types: feat, fix, chore, docs, refactor, test, perf, ci, build, style, revert"
            ]
        );
    }

    #[test]
    fn planted_commits_header_73_chars() {
        let header = format!("feat(x): {}", "a".repeat(73 - "feat(x): ".len()));
        assert_eq!(header.chars().count(), 73);
        assert_eq!(
            fixes_of("planted_commits_header_73_chars", &header),
            ["shorten the header to 72 characters"]
        );
        let fine = format!("feat(x): {}", "a".repeat(72 - "feat(x): ".len()));
        assert_eq!(fixes_of("planted_commits_header_72_chars", &fine).len(), 0);
    }

    /// The one finding of a header, as (fix, message).
    fn one_finding(test: &str, header: &str) -> (String, String) {
        let (fixture, base) = branch(test);
        fixture.write("a.txt", "a\n");
        fixture.commit(header);
        let found = check(&fixture, &base).findings;
        assert_eq!(found.len(), 1, "{found:?}");
        (found[0].fix.clone(), found[0].message.clone())
    }

    #[test]
    fn rejects_capital_summary() {
        let (_, message) = one_finding("rejects_capital_summary", "feat(x): Add y");
        assert!(message.contains("upper case"), "{message}");
    }

    #[test]
    fn rejects_final_period() {
        let (_, message) = one_finding("rejects_final_period", "feat(x): add y.");
        assert!(message.contains("ends with a period"), "{message}");
    }

    #[test]
    fn counts_header_characters_not_bytes_at_the_limit() {
        let head = "feat(x): ";
        let fits = format!("{head}{}", "\u{e9}".repeat(72 - head.len()));
        assert_eq!(fits.chars().count(), 72);
        assert!(fits.len() > 72);
        assert_eq!(fixes_of("header_72_chars_with_accent", &fits).len(), 0);
    }

    #[test]
    fn rejects_73_header_characters_with_accents() {
        let head = "feat(x): ";
        let long = format!("{head}{}", "\u{e9}".repeat(73 - head.len()));
        assert_eq!(long.chars().count(), 73);
        assert_eq!(
            fixes_of("header_73_chars_with_accent", &long),
            ["shorten the header to 72 characters"]
        );
    }

    #[test]
    fn planted_commits_short_trailer() {
        assert_eq!(
            fixes_of(
                "planted_commits_short_trailer",
                &with_trailer("No-test: not needed here")
            ),
            ["give the trailer at least 8 words"]
        );
    }

    #[test]
    fn planted_commits_trailer_outside_the_block() {
        let message = "feat(x): add y\n\nWhy y is needed.\n\n\
                       Test-change: the old test now expects the new value of the parser\n\n\
                       Co-Authored-By: Someone <someone@example.com>\n";
        assert_eq!(
            fixes_of("planted_commits_trailer_outside_the_block", message),
            [
                "move the trailer into the last paragraph with the other trailers, with no blank \
              line between them"
            ]
        );
    }

    #[test]
    fn planted_commits_blocklisted_trailer() {
        let value = "Test-change: cleanup cleanup cleanup cleanup cleanup cleanup cleanup cleanup";
        assert_eq!(
            fixes_of("planted_commits_blocklisted_trailer", &with_trailer(value)),
            ["say the real reason in the trailer"]
        );
    }

    #[test]
    fn planted_commits_docs_touches_src() {
        let (fixture, base) = branch("planted_commits_docs_touches_src");
        fixture.write(FILE, "pub fn f() {}\n");
        fixture.commit("docs: fix typo");
        let output = check(&fixture, &base);
        assert_eq!(output.examined, 1);
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(
            output.findings[0].fix,
            "use a code type; docs and chore never change crates/*/src/**"
        );
        assert_eq!(output.findings[0].path.as_deref(), Some(Path::new(FILE)));
    }

    #[test]
    fn planted_commits_merge_commit() {
        let (fixture, base) = branch("planted_commits_merge_commit");
        fixture.write("a.txt", "a\n");
        fixture.commit("feat: add a");
        fixture.git(&["switch", "--quiet", "-c", "side", &base]);
        fixture.write("b.txt", "b\n");
        fixture.commit("feat: add b");
        fixture.git(&["switch", "--quiet", "feat/x"]);
        fixture.git(&["merge", "--quiet", "--no-ff", "-m", "merge side", "side"]);
        let output = check(&fixture, &base);
        assert_eq!(output.examined, 3);
        assert_eq!(output.findings.len(), 1, "{:?}", output.findings);
        assert_eq!(
            output.findings[0].fix,
            "rebase the branch, or merge only the default branch into it"
        );
    }

    /// Commits `file` on `main` under a header that breaks the rules, then goes back to the
    /// branch. A commit of the default branch is not the branch's to answer for.
    fn advance_main(fixture: &Fixture, file: &str, text: &str) -> String {
        fixture.git(&["switch", "--quiet", "main"]);
        fixture.write(file, text);
        let tip = fixture.commit("Not a good header.");
        fixture.git(&["switch", "--quiet", "feat/x"]);
        tip
    }

    /// A branch takes in `main` as often as it needs, also through GitHub's "Update branch".
    #[test]
    fn clean_commits_merges_of_the_default_branch() {
        let (fixture, _) = branch("clean_commits_merges_of_the_default_branch");
        fixture.write("a.txt", "a\n");
        fixture.commit("feat(x): add a\n\nWhy a is needed.\n");
        advance_main(&fixture, "harness/gates.toml", "one\n");
        fixture.git(&["merge", "--quiet", "--no-ff", "--no-edit", "main"]);
        let base = advance_main(&fixture, "harness/gates.toml", "two\n");
        fixture.git(&["merge", "--quiet", "--no-ff", "--no-edit", "main"]);
        let output = check(&fixture, &base);
        assert_eq!(output.examined, 3);
        assert_eq!(output.findings, Vec::new());
    }

    /// One merge of `main` and of another branch brings in commits that `main` does not hold.
    #[test]
    fn planted_commits_merge_of_the_default_branch_and_another() {
        let (fixture, start) = branch("planted_commits_merge_of_default_and_another");
        fixture.git(&["switch", "--quiet", "-c", "side", &start]);
        fixture.write("b.txt", "b\n");
        fixture.commit("feat: add b");
        let base = advance_main(&fixture, "c.txt", "c\n");
        fixture.write("a.txt", "a\n");
        fixture.commit("feat: add a");
        fixture.git(&["merge", "--quiet", "--no-edit", "main", "side"]);
        let fixes: Vec<_> = check(&fixture, &base)
            .findings
            .into_iter()
            .map(|found| found.fix)
            .collect();
        assert_eq!(fixes, [FIX_MERGE]);
    }

    /// An edit made inside the merge is the branch's own, so the trailer rule still holds.
    #[test]
    fn planted_commits_harness_edit_inside_a_merge_of_the_default_branch() {
        let (fixture, _) = branch("planted_commits_harness_edit_inside_a_merge");
        fixture.write("a.txt", "a\n");
        fixture.commit("feat: add a");
        let base = advance_main(&fixture, "c.txt", "c\n");
        fixture.git(&["merge", "--quiet", "--no-ff", "--no-commit", "main"]);
        fixture.write("harness/gates.toml", "edited\n");
        fixture.commit("Merge branch 'main' into feat/x");
        let output = check(&fixture, &base);
        let fixes: Vec<_> = output.findings.iter().map(|found| &found.fix).collect();
        assert_eq!(fixes, [&harness_fix("harness/gates.toml")]);
    }

    /// The same for a conflict: only the file that a person resolved counts.
    #[test]
    fn planted_commits_harness_conflict_resolved_in_a_merge() {
        let (fixture, _) = branch("planted_commits_harness_conflict_in_a_merge");
        fixture.write("harness/gates.toml", "branch\n");
        fixture.commit("feat: set the gate\n\nWhy.\n\nHarness-change: QM-91\n");
        advance_main(&fixture, "harness/other.toml", "other\n");
        let base = advance_main(&fixture, "harness/gates.toml", "main\n");
        fixture.git(&[
            "merge",
            "--quiet",
            "--no-ff",
            "-X",
            "ours",
            "--no-commit",
            "main",
        ]);
        fixture.write("harness/gates.toml", "both\n");
        for (message, expected) in [
            (
                "Merge branch 'main' into feat/x",
                vec![harness_fix("harness/gates.toml")],
            ),
            (
                "Merge branch 'main' into feat/x\n\nHarness-change: QM-91\n",
                Vec::new(),
            ),
        ] {
            if expected.is_empty() {
                fixture.git(&["commit", "--quiet", "--amend", "-m", message]);
            } else {
                fixture.commit(message);
            }
            let fixes: Vec<_> = check(&fixture, &base)
                .findings
                .into_iter()
                .map(|found| found.fix)
                .collect();
            assert_eq!(fixes, expected);
        }
    }

    #[test]
    fn clean_commits_passes() {
        let fixes = fixes_of(
            "clean_commits_passes",
            "feat(guard): decide a command from guard.toml",
        );
        assert_eq!(fixes, Vec::<String>::new());
    }

    #[test]
    fn accepts_breaking_mark() {
        let fixes = fixes_of("accepts_breaking_mark", "feat(cli)!: drop the old flag");
        assert_eq!(fixes, Vec::<String>::new());
    }

    #[test]
    fn accepts_api_change_surface_id() {
        let fixes = fixes_of(
            "accepts_api_change_surface_id",
            &with_trailer("Api-change: envelope"),
        );
        assert_eq!(fixes, Vec::<String>::new());
    }

    #[test]
    fn accepts_design_path_value() {
        let fixes = fixes_of(
            "accepts_design_path_value",
            &with_trailer("Design: docs/decisions/0001-x.md"),
        );
        assert_eq!(fixes, Vec::<String>::new());
        let adr = fixes_of(
            "accepts_design_adr_value",
            &with_trailer("Design: ADR 0001"),
        );
        assert_eq!(adr, Vec::<String>::new());
    }

    #[test]
    fn design_none_keeps_the_floor() {
        assert_eq!(
            fixes_of(
                "design_none_keeps_the_floor",
                &with_trailer("Design: none, small")
            ),
            ["give the trailer at least 8 words"]
        );
    }

    #[test]
    fn other_trailers_have_no_floor() {
        let fixes = fixes_of(
            "other_trailers_have_no_floor",
            &with_trailer("Co-Authored-By: A <a@example.invalid>\nRejected: x"),
        );
        assert_eq!(fixes, Vec::<String>::new());
    }

    #[test]
    fn no_merge_base_examines_nothing() {
        let (fixture, _) = branch("no_merge_base_examines_nothing");
        let output = run(&CheckContext {
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
            root: fixture.root(),
            merge_base: None,
            staged: false,
            ci: false,
            changed_files: &[PathBuf::new()],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        })
        .unwrap();
        assert_eq!(output, CheckOutput::default());
    }

    /// A branch with one good commit, then `HEAD` detached at GitHub's test merge of it into
    /// `main`. Returns the fixture, the merge base and the pull request head.
    fn test_merge(test: &str) -> (Fixture, String, String) {
        let (fixture, base) = branch(test);
        fixture.write("a.txt", "a\n");
        let head = fixture.commit("feat(x): add y\n\nWhy y is needed.\n");
        fixture.git(&["switch", "--quiet", "--detach", "main"]);
        fixture.git(&["merge", "--quiet", "--no-ff", "--no-edit", &head]);
        (fixture, base, head)
    }

    fn check_with(fixture: &Fixture, base: &str, head: Result<String, String>) -> CheckOutput {
        let approval = Approval {
            reviews: Vec::new(),
            owners: CodeOwners::default(),
            head,
        };
        run(&CheckContext {
            project: &crate::config::project::DEFAULTS,
            policy: &crate::config::project::DEFAULTS,
            root: fixture.root(),
            merge_base: Some(base),
            staged: false,
            ci: true,
            changed_files: &[],
            packages: &[],
            approval: Some(&approval),
            place: crate::verify::plan::Place::Local,
        })
        .unwrap()
    }

    /// GitHub's test merge is no branch commit, so a verified pull request head ends the range.
    #[test]
    fn clean_commits_test_merge_of_verified_head() {
        let (fixture, base, head) = test_merge("clean_commits_test_merge_of_verified_head");
        let output = check_with(&fixture, &base, Ok(head));
        assert_eq!(output.examined, 1);
        assert_eq!(output.findings, Vec::new());
    }

    /// With no verified head, the range still ends at `HEAD`, so the merge is a finding.
    #[test]
    fn planted_commits_test_merge_without_verified_head() {
        let (fixture, base, _) = test_merge("planted_commits_test_merge_without_verified_head");
        for output in [
            check(&fixture, &base),
            check_with(&fixture, &base, Err("no event file".to_owned())),
        ] {
            assert_eq!(output.examined, 2);
            let fixes: Vec<_> = output.findings.iter().map(|found| &found.fix).collect();
            assert_eq!(fixes, [FIX_MERGE]);
        }
    }

    /// A merge the branch made is still a finding when it is the pull request head.
    #[test]
    fn planted_commits_merge_as_pull_request_head() {
        let (fixture, base) = branch("planted_commits_merge_as_pull_request_head");
        fixture.git(&["switch", "--quiet", "-c", "side", "main"]);
        fixture.write("b.txt", "b\n");
        fixture.commit("feat(x): add b\n\nWhy b is needed.\n");
        fixture.git(&["switch", "--quiet", "feat/x"]);
        fixture.write("a.txt", "a\n");
        fixture.commit("feat(x): add a\n\nWhy a is needed.\n");
        fixture.git(&["merge", "--quiet", "--no-ff", "--no-edit", "side"]);
        let head = fixture.git(&["rev-parse", "HEAD"]).trim().to_owned();
        let output = check_with(&fixture, &base, Ok(head));
        assert_eq!(output.examined, 3);
        let fixes: Vec<_> = output.findings.iter().map(|found| &found.fix).collect();
        assert_eq!(fixes, [FIX_MERGE]);
    }

    /// Runs the check on one branch commit that writes `path`, with `policy` as the merge-base
    /// copy and `head` as the branch copy of `harness/project.toml`.
    fn harness_fixes(
        test: &str,
        path: &str,
        message: &str,
        (policy, head): (&Commits, &Commits),
    ) -> Vec<String> {
        let (fixture, base) = branch(test);
        fixture.write(path, "x\n");
        fixture.commit(message);
        let with = |commits: &Commits| crate::config::project::Project {
            commits: commits.clone(),
            ..crate::config::project::Project::default()
        };
        let (policy, head) = (with(policy), with(head));
        run(&CheckContext {
            project: &head,
            policy: &policy,
            root: fixture.root(),
            merge_base: Some(&base),
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        })
        .unwrap()
        .findings
        .into_iter()
        .map(|found| found.fix)
        .collect()
    }

    /// The fix line for a commit that changes `file` with no `Harness-change:` trailer.
    fn harness_fix(file: &str) -> String {
        format!(
            "add a `Harness-change: <rule ID or file>` trailer (ruling R-11), for example \
             `git commit --amend --trailer 'Harness-change: {file}'`"
        )
    }

    #[test]
    fn planted_harness_change_without_trailer() {
        let on = Commits::default();
        assert_eq!(
            harness_fixes(
                "planted_harness_change",
                "harness/gates.toml",
                "feat(x): add y\n\nWhy y.\n",
                (&on, &on)
            ),
            [harness_fix("harness/gates.toml")]
        );
        assert_eq!(
            harness_fixes(
                "planted_harness_change_packs",
                "packs/rust/pack.toml",
                "feat(x): add y\n\nWhy y.\n",
                (&on, &on)
            ),
            [harness_fix("packs/rust/pack.toml")]
        );
    }

    #[test]
    fn harness_change_nearest_valid_inputs_stay_silent() {
        let on = Commits::default();
        let with_trailer = "feat(x): add y\n\nWhy y.\n\nHarness-change: QM-91\n";
        assert_eq!(
            harness_fixes(
                "harness_change_with_trailer",
                "harness/gates.toml",
                with_trailer,
                (&on, &on)
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            harness_fixes(
                "harness_change_other_path",
                "src/harness.py",
                "feat(x): add y\n\nWhy y.\n",
                (&on, &on)
            ),
            Vec::<String>::new()
        );
        let off = Commits {
            harness_change_globs: Vec::new(),
            ..Commits::default()
        };
        assert_eq!(
            harness_fixes(
                "harness_change_off",
                "harness/gates.toml",
                "feat(x): add y\n\nWhy y.\n",
                (&off, &off)
            ),
            Vec::<String>::new()
        );
    }

    /// The branch copy cannot turn the rule off: the merge-base copy judges.
    #[test]
    fn a_branch_cannot_turn_off_the_harness_change_rule() {
        let on = Commits::default();
        let off = Commits {
            harness_change_globs: Vec::new(),
            ..Commits::default()
        };
        assert_eq!(
            harness_fixes(
                "harness_change_branch_off",
                "runner/src/main.rs",
                "feat(x): add y\n\nWhy y.\n",
                (&on, &off)
            ),
            [harness_fix("runner/src/main.rs")]
        );
    }

    #[test]
    fn new_commit_fix_repeats_the_commit_command_with_the_trailer() {
        let fix = new_commit_fix("Harness-change", Some(Path::new("harness/gates.toml")));
        assert_eq!(
            fix,
            "add a `Harness-change: <rule ID or file>` trailer (ruling R-11) and commit again: \
             repeat your `git commit` command with `--trailer 'Harness-change: harness/gates.toml'`"
        );
        assert!(!fix.contains("--amend"), "{fix}");
    }

    #[test]
    fn new_commit_fix_without_a_path_still_gives_a_fix() {
        let fix = new_commit_fix("Harness-change", None);
        assert!(fix.contains("trailer (ruling R-11)"), "{fix}");
        assert!(fix.contains("--trailer 'Harness-change: <file>'"), "{fix}");
        assert!(!fix.contains("--amend"), "{fix}");
    }
}
