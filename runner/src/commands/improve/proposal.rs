//! The text of one proposal file (docs/improve.md, "Proposal form").

use super::ladder::{Candidate, Rung, path_tier};

/// Days from the proposal to the check of its prediction.
pub(super) const CHECK_AFTER_DAYS: u64 = 14;

/// The change a rung proposes, in one sentence.
fn change(candidate: &Candidate) -> String {
    let rule = &candidate.rule;
    let class = candidate.class.name();
    match candidate.rung {
        Rung::Reproduce => format!(
            "Reproduce `{rule}` in a clean checkout. The {} attempts concern one commit. \
             Find the cause before proposing a rule.",
            candidate.count
        ),
        Rung::Gate => format!(
            "Make the mechanical check behind `{rule}` a gate step: `{class}` failures were seen \
             {} times, so a tool finds them before review.",
            candidate.count
        ),
        Rung::Ratchet => format!(
            "Turn `{rule}` into a ratchet: record its current value as the baseline in \
             harness/quality.toml and fail only when it gets worse."
        ),
        Rung::Rule => format!(
            "Write `{rule}` down as a rule with a report-stage check (report_only = true) that \
             names the `{class}` cause seen {} times.",
            candidate.count
        ),
        Rung::Flaky => format!(
            "Find and fix what makes step `{rule}` fail and pass on one commit; until then mark \
             its failures flaky in the report."
        ),
        Rung::Planted => format!(
            "Add a planted violation that step `{rule}` must catch: it ran {} times and never \
             failed, so nothing shows it can.",
            candidate.count
        ),
        Rung::Retire => format!(
            "Review step `{rule}` for retirement. It missed a verified planted fault. \
             Compare the cost of a repair with the risk of removal."
        ),
    }
}

/// The prediction, falsifiable, with its check date.
fn prediction(candidate: &Candidate, check_date: &str) -> String {
    let rule = &candidate.rule;
    let class = candidate.class.name();
    match candidate.rung {
        Rung::Reproduce => format!(
            "The same input on the recorded commit gives the same `{class}` failure for `{rule}`. \
             Check on {check_date}. If the result differs, compare the inputs and environment."
        ),
        Rung::Gate | Rung::Rule | Rung::Ratchet | Rung::Flaky => format!(
            "In the {CHECK_AFTER_DAYS} days after adoption the ledger holds at most 1 `{class}` \
             record on `{rule}` that reached review, against {} in the window before. Check on \
             {check_date} with `harness ledger list --kind verify`; more than 1 falsifies it, \
             and the change is reverted or retired.",
            candidate.count
        ),
        Rung::Planted => format!(
            "The planted violation makes step `{rule}` fail, and its nearest valid input passes. \
             Check on {check_date}; a planted test that passes falsifies the check, and it is \
             fixed or retired."
        ),
        Rung::Retire => format!(
            "With step `{rule}` removed, no failure of its kind reaches review in the \
             {CHECK_AFTER_DAYS} days after. Check on {check_date}; one such escape falsifies it, \
             and the step comes back."
        ),
    }
}

/// The tier of the candidate and why: the rung's tier, raised to T3 by a core or protected
/// target.
#[must_use]
pub(super) fn tier(candidate: &Candidate) -> (String, String) {
    let target = candidate.rung.target();
    match path_tier(target) {
        Some(reason) => ("T3".to_owned(), reason),
        None if candidate.rung.tier() == "T3" => (
            "T3".to_owned(),
            "a gate or threshold change: owner, batched in docs/owner-queue.md".to_owned(),
        ),
        None => (
            "T2".to_owned(),
            "a report-stage item: merge on green CI plus an independent review".to_owned(),
        ),
    }
}

/// The proposal text for `candidate`, dated `now`.
#[must_use]
pub(super) fn text(candidate: &Candidate, now: u64) -> String {
    let date: String = crate::clock::utc_time(now).chars().take(10).collect();
    let check: String = crate::clock::utc_time(now + CHECK_AFTER_DAYS * 86_400)
        .chars()
        .take(10)
        .collect();
    let (tier, why) = tier(candidate);
    let evidence: Vec<String> = candidate
        .evidence
        .iter()
        .map(|line| format!("- .harness/ledger/{line}"))
        .collect();
    format!(
        "# Proposal: {rung} `{rule}` ({class})\n\n\
         Status: **Proposed** (`harness improve`, {date})\n\
         Tier: {tier} ({why})\n\
         Repository: {repo}\n\
         Rule: {rule}\n\
         Ladder: {rung}\n\
         Target: {target}\n\n\
         ## Change\n\n{change}\n\n\
         ## Evidence\n\n{evidence}\n\n\
         Confirm which records refer to independent incidents. A retry supplies no new incident.\n\n\
         ## Prediction\n\n{prediction}\n\n\
         ## Adoption door\n\n\
         - [ ] Planted violation: a fixture with one `{class}` case on `{rule}` that the change \
         reports.\n\
         - [ ] Nearest valid input: the closest correct input stays silent.\n\
         - [ ] Starts in report stage; a gate only after the prediction held.\n\
         - [ ] Retirement rule: require a verified missed fault before considering retirement.\n\
         - [ ] In flight: add this file to docs/harness/in-flight.md as a list item with \
         `Status: open` and `Branch: <your branch>` when its pull request opens, and close it \
         after the check date. The `in-flight` check reads the merge-base copy.\n",
        rung = candidate.rung.name(),
        repo = candidate.repo,
        rule = candidate.rule,
        class = candidate.class.name(),
        target = candidate.rung.target(),
        change = change(candidate),
        evidence = evidence.join("\n"),
        prediction = prediction(candidate, &check),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Class;

    fn candidate(rung: Rung) -> Candidate {
        Candidate {
            repo: "repo-a".into(),
            rung,
            class: Class::Lint,
            rule: "QM-07".to_owned(),
            evidence: vec!["verify.jsonl:3 (ts repo lint: x)".to_owned()],
            count: 2,
        }
    }

    #[test]
    fn every_proposal_has_the_four_parts_and_a_tier() {
        for rung in [
            Rung::Gate,
            Rung::Ratchet,
            Rung::Rule,
            Rung::Flaky,
            Rung::Planted,
            Rung::Retire,
            Rung::Reproduce,
        ] {
            let text = text(&candidate(rung), 1_795_000_000);
            for heading in [
                "## Change",
                "## Evidence",
                "## Prediction",
                "## Adoption door",
            ] {
                assert!(text.contains(heading), "{rung:?}: {text}");
            }
            assert!(text.contains("Check on 2026-12-02"), "{rung:?}: {text}");
            assert!(text.contains("- .harness/ledger/verify.jsonl:3"), "{text}");
            assert!(text.contains("Nearest valid input"), "{text}");
        }
    }

    #[test]
    fn gate_and_protected_targets_are_t3_and_report_items_t2() {
        assert_eq!(tier(&candidate(Rung::Gate)).0, "T3");
        assert!(
            tier(&candidate(Rung::Gate))
                .1
                .contains("harness/gates.toml is a core path")
        );
        assert_eq!(tier(&candidate(Rung::Retire)).0, "T3");
        assert_eq!(tier(&candidate(Rung::Rule)).0, "T2");
        assert_eq!(tier(&candidate(Rung::Planted)).0, "T2");
    }
}
