//! Reads what the rows about past runs compare: the ledger, the state of the files, the reviews and
//! the plan of the steps.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{CheckContext, ProjectFacts, ReadingCell};
use crate::config::gates::{Action, GatesFile, Overlap, Step};
use crate::engine::answer::Reason;
use crate::engine::facts::Change;
use crate::ledger::{self, verdicts::Marker};
use crate::measures::{PastRuns, StepWay};
use crate::mutants::MutantReport;
use crate::{exit::HarnessError, git};

/// So much of the ledger is read: more than a thousand runs.
const BYTES: u64 = 1 << 20;

/// Git is asked for the tree of so many reviewed commits, the last ones.
const REVIEWS: usize = 50;

/// Programs that build and do nothing else, with their first words.
const BUILDS: &[&[&str]] = &[
    &["cargo", "build"],
    &["cargo", "check"],
    &["go", "build"],
    &["tsc"],
    &["npm", "run", "build"],
    &["pnpm", "build"],
    &["pnpm", "run", "build"],
    &["yarn", "build"],
    &["yarn", "run", "build"],
    &["uv", "build"],
    &["make", "build"],
];

/// # Errors
///
/// [`Reason::Unreadable`] for a ledger or a gates file that is there and cannot be read.
pub(super) fn read(
    ctx: &CheckContext<'_>,
    cell: &ReadingCell,
    project: &ProjectFacts,
    change: &Change,
) -> Result<PastRuns, Reason> {
    let unreadable = |_error: HarnessError| Reason::Unreadable;
    let root = ctx.root;
    let (ledger_root, repo) = ledger::location_for(root, None);
    let (mut runs, damaged) = ledger::recent(&ledger_root, "run", BYTES).map_err(unreadable)?;
    // The repositories of a workspace share one ledger.
    runs.retain(|run| run.repo == repo);
    let enabled =
        |id| cell.includes_scheduled && project.catalog.find(id).is_some_and(|row| !row.text.off);
    let probes = if enabled("cache-false-reuse") {
        cache_probes(&ledger_root, &repo)
    } else {
        Err(Reason::UndeclaredFact)
    };
    let judgments = if enabled("false-stops") {
        ledger::verdicts::CheckJudgment::read(&ledger_root, &repo, BYTES)
    } else {
        Err(Reason::UndeclaredFact)
    };
    let values = if cell.includes_scheduled {
        scheduled_values(&ledger_root, &repo)
    } else {
        Err(Reason::UndeclaredFact)
    };
    let head = git::tree_id(root, "HEAD");
    let claims = enabled("claims-with-proof");
    let message = claims.then(|| head_message(change)).flatten();
    let claim_bases = if message.is_some_and(has_claim) {
        claim_trees(root, change, head.as_deref())
    } else {
        Err(Reason::UndeclaredFact)
    };
    let receipts = if claim_bases.is_ok()
        && message.is_some_and(|text| !crate::trailers::find(text, "Test-fixed").is_empty())
    {
        ledger::snapshot(
            &ledger_root,
            "test-results.jsonl",
            BYTES,
            |item: &ledger::TestReceipt| item.repo == repo,
        )
    } else {
        Err(Reason::UndeclaredFact)
    };
    let marks = project.marks.as_deref().unwrap_or_default();
    let marks = marks.iter().filter(|mark| mark.by != Marker::Author);
    let reviews: BTreeSet<(&str, Option<&str>)> = marks
        .rev()
        .map(|mark| (mark.tree.as_str(), mark.session.as_deref()))
        .take(REVIEWS)
        .collect();
    let reviews = reviews.into_iter().map(|(id, session)| {
        // A mark names a commit or a tree. The commit can be gone after a rebase.
        let tree = git::tree_id(root, id).unwrap_or_else(|| id.to_owned());
        (tree, session.map(str::to_owned))
    });
    let gates = GatesFile::load(root).map_err(unreadable)?;
    let mutants = cell
        .run_dir()
        .ok_or(Reason::ToolAbsent)
        .and_then(|folder| MutantReport::read(&folder.join(MutantReport::FILE)));
    let mutants_clean = enabled("unasked-decisions")
        && mutants.is_ok()
        && clean_revision(root, change, head.as_deref()).is_ok();
    Ok(PastRuns {
        runs,
        judgments,
        work_report: work_report(&ledger_root, &repo, root, &enabled),
        probes,
        claim_bases,
        receipts,
        values,
        damaged,
        states: states(cell, head),
        reviews: reviews.collect(),
        steps: ways(&gates),
        evidence: cell.evidence(),
        mutants,
        mutants_clean,
    })
}

fn states(cell: &ReadingCell, head: Option<String>) -> Vec<(String, String)> {
    let open = cell.tree().and_then(git::FilesTree::at_start);
    let open = open.filter(|open| head.as_deref() != Some(open));
    [("HEAD", head), ("open files", open.map(str::to_owned))]
        .into_iter()
        .filter_map(|(name, tree)| Some((name.to_owned(), tree?)))
        .collect()
}

fn work_report(
    root: &Path,
    repo: &str,
    checkout: &Path,
    enabled: &impl Fn(&'static str) -> bool,
) -> Result<ledger::work::Report, Reason> {
    let events = [
        "copied-oracle",
        "seen-red",
        "right-code-lost",
        "actions-outside-task",
        "facts-at-hand",
        "hidden-state",
    ]
    .into_iter()
    .any(enabled);
    let effort = enabled("owner-effort");
    let decisions = enabled("unasked-decisions");
    let questions = decisions
        || enabled("normal-form")
        || enabled("design-questions")
        || enabled("hidden-state")
        || enabled("unasked-surface");
    let outcomes = [
        "pass-at-k",
        "reviewer-calibration",
        "defect-removal-efficiency",
        "faults-left-estimate",
    ]
    .into_iter()
    .any(enabled);
    if !events && !effort && !outcomes && !questions {
        return Err(Reason::UndeclaredFact);
    }
    let mut reports =
        ledger::snapshot(root, "work.jsonl", BYTES, |item: &ledger::work::Report| {
            item.repo == repo
        })?;
    let mut report = reports.pop().ok_or(Reason::NotRecorded)?;
    if !reports.is_empty() {
        return Err(Reason::PartUnread);
    }
    if !events {
        report.session = None;
    }
    if !questions {
        report.review = None;
    }
    if !decisions {
        report.decisions = None;
    }
    if (report.session.is_some()
        || report.reviews.is_some()
        || report.review.is_some()
        || report.decisions.is_some())
        && !git::head_and_clean(checkout).is_ok_and(|(_, clean)| clean)
    {
        report.session = None;
        report.decisions = None;
        report.reviews = None;
        report.review = None;
    }
    if !effort
        || (report.period.is_some()
            && (git::partial::is_partial(checkout).unwrap_or(true)
                || git::folders(checkout)
                    .is_none_or(|(_, shared)| shared.join("shallow").try_exists().unwrap_or(true))))
    {
        report.period = None;
    }
    Ok(report)
}

fn cache_probes(root: &Path, repo: &str) -> Result<Vec<ledger::CacheProbe>, Reason> {
    ledger::snapshot(
        root,
        "cache-probes.jsonl",
        BYTES,
        |group: &ledger::CacheProbe| group.repo == repo,
    )
}

fn scheduled_values(root: &Path, repo: &str) -> Result<Vec<ledger::Entry>, Reason> {
    let (mut values, broken) =
        ledger::recent(root, "value", BYTES).map_err(|_io| Reason::Unreadable)?;
    if broken != 0 {
        return Err(Reason::PartUnread);
    }
    values.retain(|v| v.repo == repo && v.kind == "value" && v.check == "scheduled");
    Ok(values)
}

fn head_message(change: &Change) -> Option<&str> {
    let head = change.head.as_deref()?;
    change
        .commits
        .iter()
        .find(|commit| commit.sha == head)
        .map(|commit| commit.message.as_str())
}

fn has_claim(message: &str) -> bool {
    ["Check-passed", "Function-removed", "Test-fixed"]
        .iter()
        .any(|field| !crate::trailers::find(message, field).is_empty())
}

/// A claim about a commit cannot be checked against a later edit or a different checkout.
fn clean_revision(root: &Path, change: &Change, head: Option<&str>) -> Result<(), Reason> {
    let id = change.head.as_deref().ok_or(Reason::NotRecorded)?;
    let (current, clean) = git::head_and_clean(root).map_err(|_git| Reason::Unreadable)?;
    if !clean
        || current.as_deref() != Some(id)
        || head.is_none()
        || git::tree_id(root, id).as_deref() != head
    {
        return Err(Reason::OtherTree);
    }
    Ok(())
}

fn claim_trees(root: &Path, change: &Change, head: Option<&str>) -> Result<Vec<String>, Reason> {
    clean_revision(root, change, head)?;
    let bases = change.bases.as_ref().map_err(|why| *why)?;
    bases
        .iter()
        .map(|base| git::tree_id(root, base).ok_or(Reason::NoMergeBase))
        .collect()
}

/// How the steps of `harness verify` run beside each other.
fn ways(gates: &GatesFile) -> BTreeMap<String, StepWay> {
    let steps = gates.full.iter().chain(&gates.fast);
    steps.map(|step| (step.id.clone(), way(step))).collect()
}

fn way(step: &Step) -> StepWay {
    match &step.action {
        Action::Check(_) => StepWay::Check,
        Action::Program { .. } if step.overlap == Overlap::Allowed => StepWay::Beside,
        Action::Program { program, args } => {
            let name = Path::new(program).file_name().unwrap_or_default();
            let words = std::iter::once(name.to_string_lossy());
            let words: Vec<_> = words.chain(args.iter().map(Into::into)).collect();
            let is_build = BUILDS
                .iter()
                .any(|own| words.iter().zip(*own).filter(|(a, b)| a == *b).count() == own.len());
            if is_build {
                StepWay::Build
            } else {
                StepWay::Alone
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reviewed(test: &str) -> crate::fixture::Fixture {
        let project = crate::fixture::Fixture::new(test);
        project.git_init();
        project.write(".gitignore", ".harness/\n");
        project.write("a.py", "x = 1\n");
        project.commit("feat: start");
        let tree = git::tree_id(project.root(), "HEAD").unwrap();
        let record = serde_json::json!({"repo":"demo","review":{"tree":tree,"answers":[["key","owner",true,"a.py",1]]}});
        project.write(".harness/ledger/work.jsonl", &record.to_string());
        project
    }

    #[test]
    fn design_questions_can_read_answers_without_unrelated_rows() {
        let project = reviewed("isolated_design_review");
        let root = project.root();
        let report = work_report(root, "demo", root, &|id| id == "design-questions").unwrap();
        assert!(report.review.is_some());
        let other = work_report(root, "demo", root, &|id| id == "owner-effort").unwrap();
        assert!(other.review.is_none());
    }

    #[test]
    fn a_staged_change_invalidates_review_even_if_the_working_file_matches_head() {
        let project = reviewed("staged_design_review");
        project.write("a.py", "x = 2\n");
        project.git(&["add", "a.py"]);
        project.write("a.py", "x = 1\n");
        let root = project.root();
        assert!(!git::head_and_clean(root).unwrap().1);
        let report = work_report(root, "demo", root, &|_| true).unwrap();
        assert!(report.review.is_none());
    }

    #[test]
    fn a_step_that_only_builds_is_told_by_its_first_words() {
        let gates = |program: &str, args: &str, more: &str| {
            let text = format!(
                "version = 1\n[repo]\ndefault_branch = \"main\"\n[[fast]]\nid = \"own\"\n\
                 program = \"{program}\"\nargs = [{args}]\nparser = \"exit-code\"\n\
                 measure = \"QM-01\"\ntimeout_s = 30\n{more}"
            );
            let gates = GatesFile::from_toml_with(&text, crate::checks::CHECKS).unwrap();
            ways(&gates).remove("own").unwrap()
        };
        assert_eq!(
            gates("cargo", "\"build\", \"--locked\"", ""),
            StepWay::Build
        );
        assert_eq!(gates("cargo", "\"test\"", ""), StepWay::Alone);
        assert_eq!(gates("go", "", ""), StepWay::Alone);
        assert_eq!(gates("tsc", "\"--noEmit\"", ""), StepWay::Build);
        assert_eq!(
            gates("cargo", "\"build\"", "parallel = true\n"),
            StepWay::Beside
        );
    }
}
