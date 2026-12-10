//! `in-flight` (design D-7 item 5, finding S11): one harness change in flight at a time,
//! checked against the merge base instead of taken on the agent's word.
//!
//! `docs/harness/in-flight.md` lists harness changes. An entry is a list item (`- ` or `* `)
//! naming the change, with indented `Status: open|closed` and `Branch: <name>` lines:
//!
//! ```text
//! - docs/harness/proposals/2026-12-06-gate-fmt-qm-05.md
//!   Status: open
//!   Branch: harness/gate-fmt
//! ```
//!
//! The check reads the merge-base copy of the file, so a branch cannot close another branch's
//! entry for itself. It finds:
//!
//! - a branch whose head copy opens more than one new entry;
//! - a branch that opens an entry, or carries a commit with a `Harness-change:` trailer, while
//!   the merge-base copy names an open entry of another branch (an open entry with no
//!   `Branch:` line counts as another branch's).
//!
//! `examined` is the count of branch commits plus the entries read at both ends. It starts in
//! report stage (`report_only`), as every new check does (design D-7 item 4).

use std::path::Path;

use crate::checks::{CheckContext, CheckOutput};
use crate::exit::HarnessError;
use crate::record::Finding;

/// The in-flight file, relative to the root.
pub const FILE: &str = "docs/harness/in-flight.md";

/// The measure of a finding: a report row under the commits row (Proposed).
pub const QM: &str = "QM-91.in-flight";

/// One entry of the in-flight file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// The text of the list item: the change it names.
    pub name: String,
    /// True when its `Status:` line says open.
    pub open: bool,
    /// The `Branch:` line, when there is one.
    pub branch: Option<String>,
}

/// The value of a `Key: value` line, without regard to case or bold marks, when `line` is one.
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let line = line.trim().trim_start_matches(['-', '*', '|', ' ']);
    let (name, value) = line.split_once(':')?;
    name.trim()
        .eq_ignore_ascii_case(key)
        .then(|| value.trim().trim_matches('*').trim())
}

/// The entries of an in-flight file text. A `Status: open` line before any list item makes
/// one unnamed entry, so the older form of the file still counts.
#[must_use]
pub fn entries(text: &str) -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let item =
            line.len() == trimmed.len() && (trimmed.starts_with("- ") || trimmed.starts_with("* "));
        if let Some(status) = field(line, "status") {
            if found.is_empty() {
                found.push(Entry::default());
            }
            if let Some(last) = found.last_mut() {
                last.open = status.eq_ignore_ascii_case("open");
            }
        } else if let Some(branch) = field(line, "branch") {
            if let Some(last) = found.last_mut() {
                last.branch = Some(branch.to_owned());
            }
        } else if item {
            found.push(Entry {
                name: trimmed.get(2..).unwrap_or_default().trim().to_owned(),
                ..Entry::default()
            });
        }
    }
    found
}

/// True when the file under `root` names an open entry.
#[must_use]
pub fn has_open(root: &Path) -> bool {
    let text = std::fs::read_to_string(root.join(FILE)).unwrap_or_default();
    entries(&text).iter().any(|entry| entry.open)
}

/// The branch the check runs for: the checked-out branch, else the pull request head branch
/// that GitHub Actions names.
fn branch_of(root: &Path) -> Result<Option<String>, HarnessError> {
    if let Some(branch) = crate::git::current_branch(root)? {
        return Ok(Some(branch));
    }
    Ok(std::env::var("GITHUB_HEAD_REF")
        .ok()
        .filter(|name| !name.is_empty()))
}

/// Runs the check.
///
/// # Errors
///
/// Returns the error of git.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    let Some(base) = ctx.merge_base else {
        return Ok(CheckOutput {
            skipped: Some("no merge base".to_owned()),
            ..CheckOutput::default()
        });
    };
    let at_base = entries(&crate::git::show(ctx.root, base, FILE)?.unwrap_or_default());
    let at_head = entries(&std::fs::read_to_string(ctx.root.join(FILE)).unwrap_or_default());
    let commits = crate::git::commits(ctx.root, base)?;
    let key = &ctx.policy.commits.harness_change_trailer;
    let harness_commits: Vec<String> = commits
        .iter()
        .filter(|commit| {
            crate::trailers::find(&commit.message, key)
                .iter()
                .any(|value| !value.trim().is_empty())
        })
        .map(|commit| commit.sha.chars().take(7).collect())
        .collect();
    let branch = branch_of(ctx.root)?;
    let examined = commits.len() + at_base.len() + at_head.len();
    // No branch commit and no entry: nothing to judge, which is no `examined nothing` fault.
    let skipped =
        (examined == 0).then(|| "no branch commits and no in-flight entries to judge".to_owned());
    Ok(CheckOutput {
        examined: u64::try_from(examined).unwrap_or(u64::MAX),
        findings: findings(&at_base, &at_head, &harness_commits, branch.as_deref()),
        skipped,
        note: None,
    })
}

/// The findings for the entries at the merge base and the head, the short SHAs of the branch
/// commits with a `Harness-change:` trailer, and the branch name.
#[must_use]
pub fn findings(
    at_base: &[Entry],
    at_head: &[Entry],
    harness_commits: &[String],
    branch: Option<&str>,
) -> Vec<Finding> {
    let finding = |message: String, fix: &str| Finding {
        qm: QM.to_owned(),
        path: Some(FILE.into()),
        line: None,
        value: None,
        limit: None,
        message,
        fix: fix.to_owned(),
    };
    let opened: Vec<&Entry> = at_head
        .iter()
        .filter(|entry| {
            entry.open
                && !at_base
                    .iter()
                    .any(|old| old.open && old.name == entry.name && old.branch == entry.branch)
        })
        .collect();
    let mut found = Vec::new();
    if opened.len() > 1 {
        found.push(finding(
            format!(
                "the branch opens {} harness changes ({}); one change in flight at a time",
                opened.len(),
                names(&opened)
            ),
            "keep one open entry and propose the others after it closes",
        ));
    }
    let others: Vec<&Entry> = at_base
        .iter()
        .filter(|entry| entry.open && (branch.is_none() || entry.branch.as_deref() != branch))
        .collect();
    if !others.is_empty() && (!opened.is_empty() || !harness_commits.is_empty()) {
        let what = if opened.is_empty() {
            format!("Harness-change commits {}", harness_commits.join(", "))
        } else {
            format!("a new open entry ({})", names(&opened))
        };
        found.push(finding(
            format!(
                "the branch adds {what} while the merge base names an open harness change of \
                 another branch ({})",
                names(&others)
            ),
            "wait until that change closes, or ask a person to run `harness improve --force`",
        ));
    }
    found
}

fn names(entries: &[&Entry]) -> String {
    entries
        .iter()
        .map(|entry| {
            let name = if entry.name.is_empty() {
                "unnamed"
            } else {
                entry.name.as_str()
            };
            match &entry.branch {
                Some(branch) => format!("{name} on {branch}"),
                None => name.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN_A: &str = "# In flight\n\n- proposals/a.md\n  Status: open\n  Branch: harness/a\n";

    fn shas(list: &[&str]) -> Vec<String> {
        list.iter().map(|sha| (*sha).to_owned()).collect()
    }

    #[test]
    fn entries_read_status_and_branch() {
        let found = entries(&format!("{OPEN_A}- proposals/b.md\n  Status: **closed**\n"));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "proposals/a.md");
        assert!(found[0].open);
        assert_eq!(found[0].branch.as_deref(), Some("harness/a"));
        assert!(!found[1].open);
        assert!(entries("# In flight\n\nStatus: open\n")[0].open);
    }

    /// The planted violations: a Harness-change commit and a second open entry while another
    /// branch's change is open at the merge base, and two entries opened at once.
    #[test]
    fn a_second_change_in_flight_is_a_finding() {
        let base = entries(OPEN_A);
        let commit = findings(&base, &base, &shas(&["abc1234"]), Some("harness/b"));
        assert_eq!(commit.len(), 1, "{commit:?}");
        assert!(
            commit[0].message.contains("Harness-change commits abc1234"),
            "{commit:?}"
        );
        let head = entries(&format!(
            "{OPEN_A}- proposals/b.md\n  Status: open\n  Branch: harness/b\n"
        ));
        let entry = findings(&base, &head, &[], Some("harness/b"));
        assert!(
            entry[0]
                .message
                .contains("a new open entry (proposals/b.md")
        );
        let two =
            entries("- a.md\n  Status: open\n  Branch: x\n- b.md\n  Status: open\n  Branch: x\n");
        let both = findings(&[], &two, &[], Some("x"));
        assert!(
            both[0].message.contains("opens 2 harness changes"),
            "{both:?}"
        );
    }

    /// The nearest valid inputs: the open change's own branch, a branch with no harness
    /// change, and any change once the entry is closed.
    #[test]
    fn one_change_at_a_time_passes() {
        let base = entries(OPEN_A);
        assert_eq!(
            findings(&base, &base, &shas(&["abc1234"]), Some("harness/a")),
            Vec::new()
        );
        assert_eq!(findings(&base, &base, &[], Some("feat/x")), Vec::new());
        let closed = entries(&OPEN_A.replace("open", "closed"));
        let head = entries("- b.md\n  Status: open\n  Branch: harness/b\n");
        assert_eq!(
            findings(&closed, &head, &shas(&["abc1234"]), Some("harness/b")),
            Vec::new()
        );
    }

    /// The check reads the merge-base copy: a branch that closes another branch's entry in its
    /// own copy still gets the finding for its Harness-change commit.
    #[test]
    fn the_merge_base_copy_judges_the_branch() {
        let fixture = crate::fixture::Fixture::new("in_flight_run");
        fixture.git_init();
        fixture.write(FILE, OPEN_A);
        let base = fixture.commit("docs: open a");
        fixture.git(&["checkout", "--quiet", "-b", "harness/b"]);
        fixture.write(FILE, &OPEN_A.replace("open", "closed"));
        fixture.commit("docs: close a\n\nHarness-change: docs/harness/in-flight.md");
        let defaults = &crate::config::project::DEFAULTS;
        let context = CheckContext {
            project: defaults,
            policy: defaults,
            root: fixture.root(),
            merge_base: Some(&base),
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        };
        let output = run(&context).unwrap();
        assert_eq!(output.findings.len(), 1, "{output:?}");
        assert!(
            output.findings[0]
                .message
                .contains("open harness change of another branch (proposals/a.md on harness/a)"),
            "{output:?}"
        );
        assert_eq!(output.examined, 3);
    }
}
