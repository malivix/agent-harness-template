//! The parser `facts`: the answer of an adapter becomes the result of its step.
//!
//! The runner asks with [`Asked`], judges the probes, turns each doubt into a gap and lets the
//! unit of each row speak about the rest, as it does for the profile. The adapter gives facts and
//! no verdict.

mod asked;
mod beside;
mod case;
mod case_commit;
mod case_run;
mod expected;
mod made_files;
mod row_cases;

pub use asked::Asked;
pub use beside::Beside;
pub use case::{Case, is_seen};
pub use case_commit::CaseCommit;
pub use case_run::CaseRun;
pub use expected::Expected;
pub use row_cases::RowCases;

use std::collections::BTreeSet;
use std::time::Duration;

use crate::adapters::Evidence;
use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::config::declared::Declared;
use crate::engine::answer::{BaseValue, Claim, Finding, Gap, Newness, Outcome, Reason};
use crate::exit::HarnessError;
use crate::measures::{Catalog, Crossing, Judged, UNITS};
use crate::record;

/// Judges the answer that the program of a step wrote, and keeps it for the measures of the run.
///
/// # Errors
///
/// When the step asked nothing. An answer without its question cannot be believed.
pub fn parse(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let (Some(question), Some(measure)) = (context.question, &context.spec.measure) else {
        return Err(HarnessError::Usage(
            "the parser `facts` needs a step that asks an adapter".to_owned(),
        ));
    };
    // A clock that was set back must not make a late answer good.
    let spent = context.started.elapsed().unwrap_or(Duration::MAX);
    let evidence = question.asked.answer(output, spent);
    let project = question.cell.project(question.when);
    let project = project.map_err(HarnessError::Usage)?;
    let declared = project.declared.as_ref().map_err(|reason| *reason);
    let result = if matches!(
        evidence.adapter.as_str(),
        "outside_lists" | "licences" | "builds" | "named_tests"
    ) {
        let shared = question
            .cell
            .for_run(question.when)
            .map_err(HarnessError::Usage)?;
        result_with(&evidence, &project.catalog, measure, |row| {
            crate::checks::measures::judge_lookup((shared, project), row, &evidence)
        })
    } else {
        result(&evidence, (&project.catalog, declared), measure)
    };
    question.cell.keep_evidence(evidence);
    Ok(result)
}

/// The result of a step from an answer that [`Asked::answer`] has checked. Each entry counts
/// against `measure`.
///
/// A finding is what is beyond the limit of its row, also when nobody knows whether it is new: then
/// it says so. The licence comparison reports only confirmed additions.
/// What cannot be judged is in `unread`, and then fewer items were examined than expected.
#[must_use]
pub fn result(
    evidence: &Evidence,
    (catalog, declared): (&Catalog, Result<&Declared, Reason>),
    measure: &str,
) -> CheckOutput {
    result_with(evidence, catalog, measure, |row| {
        let entry = UNITS
            .iter()
            .find(|entry| entry.unit.name() == row.unit)
            .ok_or(Reason::NotBuilt)?;
        let beside = Beside {
            evidence: Some(evidence),
            declared,
            ..Beside::NOTHING
        };
        Case::default().judge(row, entry.unit, beside)
    })
}

fn result_with(
    evidence: &Evidence,
    catalog: &Catalog,
    measure: &str,
    judge: impl Fn(&crate::measures::Row) -> Result<Judged, Reason>,
) -> CheckOutput {
    let mut output = CheckOutput::default();
    let mut names: Vec<&str> = evidence.done.keys().map(String::as_str).collect();
    names.extend(evidence.left_out.iter().map(|item| &*item.row));
    names.sort_unstable();
    names.dedup();
    let mut done = 0;
    for name in names {
        let start = output.unread.len();
        let row = catalog.find(name);
        let judged = row.ok_or(Reason::NotBuilt).and_then(&judge);
        let mut values = 0;
        match judged {
            Ok(judged) => {
                if let Outcome::Found { rows, .. } = &judged.outcome {
                    values = rows.len();
                }
                let claim = row.map_or(Claim::Value, |row| row.text.claim);
                add(&mut output, judged, (claim, measure));
            }
            Err(reason) => output.unread.push(Gap::whole(reason)),
        }
        let items = evidence.done.get(name).map_or(&[][..], Vec::as_slice);
        done += if matches!(evidence.adapter.as_str(), "builds" | "named_tests")
            || matches!(
                name,
                "look-alike-package"
                    | "new-dependency-admission"
                    | "ossf-criticality"
                    | "cvss"
                    | "epss"
                    | "scorecard"
                    | "slsa-level"
            ) {
            let count = if matches!(name, "cvss" | "epss" | "scorecard") {
                // The request names one report. Each check contributes a value or a gap.
                values
            } else {
                checked_items(name, items, evidence, &mut output.unread, start)
            };
            if let Some(label) = match name {
                _ if evidence.adapter == "named_tests" => Some(name),
                "reproducible-build" => Some("repeat build"),
                "setup-idempotence" => Some("setup"),
                "destroyed-stateful-parts" => Some("plan"),
                "infrastructure-drift" => Some("drift"),
                "look-alike-package" => Some("spelling"),
                "new-dependency-admission" => Some("admission"),
                "ossf-criticality" => Some("criticality"),
                "cvss" | "epss" | "scorecard" => Some(name),
                "slsa-level" => Some("provenance"),
                _ => None,
            } {
                distinguish_build_gaps(label, &mut output.unread[start..]);
            }
            count
        } else {
            items.len()
        };
    }
    // Several rows can wait for one report.
    let mut seen = BTreeSet::new();
    output.unread.retain(|gap| seen.insert(gap.clone()));
    output.examined = done as u64;
    output.expected = Some((done + output.unread.len()) as u64);
    output
}

// A package can lack both a size and a repeat comparison. Keep the two
// missing results distinct when gaps are deduplicated across measures.
fn distinguish_build_gaps(label: &str, gaps: &mut [Gap]) {
    for gap in gaps {
        if gap.path.as_os_str().is_empty() {
            if matches!(label, "cvss" | "epss") {
                gap.path = std::path::PathBuf::from(label).into();
            }
        } else {
            gap.path = std::path::PathBuf::from(format!("{label}: {}", gap.path.display())).into();
        }
    }
}

// A receipt can exist for an unreadable manifest. Its item is already a
// gap. If the entire row was rejected, none of its receipts earn credit.
fn checked_items(
    row: &str,
    items: &[String],
    evidence: &Evidence,
    gaps: &mut Vec<Gap>,
    start: usize,
) -> usize {
    let missing = &gaps[start..];
    if let Some(whole) = missing.iter().find(|g| g.path.as_os_str().is_empty()) {
        let why = whole.reason;
        let mut keys: std::collections::BTreeMap<_, _> =
            items.iter().map(|name| (name.as_str(), why)).collect();
        for left in evidence.left_out_of(row) {
            if left.item != crate::adapters::LeftOut::WHOLE_ROW {
                keys.insert(&left.item, left.reason());
            }
        }
        if !keys.is_empty() {
            gaps.truncate(start);
            gaps.extend(keys.into_iter().map(|(name, reason)| {
                Gap::file(&std::sync::Arc::from(std::path::Path::new(name)), reason)
            }));
        }
        return 0;
    }
    let open: BTreeSet<_> = missing.iter().filter_map(|gap| gap.path.to_str()).collect();
    items
        .iter()
        .filter(|name| !open.contains(name.as_str()))
        .count()
}

/// Why nobody can compare a value.
fn no_base(finding: &Finding) -> Reason {
    let mut bases = finding.sides.bases.iter();
    let why = bases.find_map(|base| match base {
        BaseValue::Unknown(reason) => Some(*reason),
        BaseValue::Known { .. } | BaseValue::Absent => None,
    });
    why.unwrap_or(Reason::NoMergeBase)
}

fn add(output: &mut CheckOutput, judged: Judged, (claim, measure): (Claim, &str)) {
    match judged.outcome {
        Outcome::Found { rows, open, .. } => {
            output.unread.extend(open);
            for ((finding, newness), crossing) in rows.into_iter().zip(judged.crossings) {
                match crossing {
                    Crossing::Within | Crossing::NoMark => {}
                    Crossing::TooFew => {
                        output.unread.push(finding.place.gap(Reason::TooFewValues));
                    }
                    Crossing::NotComparable if judged.row.0 == "licence-conflicts" => {
                        let why = match newness {
                            Newness::NotKnown(gap) => gap.reason,
                            Newness::New | Newness::Old | Newness::NotAsked => no_base(&finding),
                        };
                        output.unread.push(crate::measures::licence_gap(
                            finding
                                .place
                                .path
                                .as_deref()
                                .unwrap_or_else(|| std::path::Path::new("")),
                            finding.place.name.as_deref().unwrap_or_default(),
                            why,
                        ));
                    }
                    Crossing::NotComparable if claim == Claim::Value => {
                        output.unread.push(finding.place.gap(no_base(&finding)));
                    }
                    Crossing::Beyond | Crossing::ByUnit | Crossing::NotComparable => {
                        let mut entry = entry(&finding, judged.row.0, measure);
                        if let Newness::NotKnown(gap) = newness {
                            let why = format!(" (not known if new: {})", gap.reason);
                            entry.message.push_str(&why);
                        }
                        output.findings.push(entry);
                    }
                }
            }
        }
        Outcome::Unknown { why, open, .. } if open.is_empty() => {
            output.unread.extend(why.into_iter().map(Gap::whole));
        }
        Outcome::Unknown { open, .. } => output.unread.extend(open),
        // What was unread before the change too is in the profile.
        Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::NotHere => {}
    }
}

fn entry(finding: &Finding, row: &str, measure: &str) -> record::Finding {
    let place = &finding.place;
    let name = place.name.as_deref().unwrap_or_default();
    let words = [row, name, &finding.text];
    let words = words.into_iter().filter(|word| !word.is_empty());
    record::Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: measure.to_owned(),
        path: place.path.as_ref().map(|path| path.to_path_buf()),
        line: place.lines.map(|lines| lines.first),
        value: Some(finding.sides.head.to_string()),
        limit: None,
        message: words.collect::<Vec<_>>().join(": "),
        fix: "fix the cause; the profile says how far this row can be trusted".to_owned(),
    }
}

#[cfg(test)]
mod tests;
