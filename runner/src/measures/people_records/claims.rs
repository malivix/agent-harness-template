//! Compare explicit statements in the checked commit with evidence for those files.
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::SideSet;
use crate::measures::{Answers, MeasureId, View};
use crate::trailers;
use definitions::Definitions;
use records::Records;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod definitions;
mod records;

pub(super) const ROW: MeasureId = MeasureId("claims-with-proof");

/// Only the supported trailer values enter the comparison. Never quote arbitrary text.
#[derive(Default)]
struct Totals {
    bases: usize,
    proven: usize,
    contradicted: usize,
    open: usize,
}

impl Totals {
    fn record(&mut self, out: &mut Answers<'_>, place: Place, proof: Option<bool>, text: &str) {
        match proof {
            Some(true) => self.proven += 1,
            Some(false) => {
                self.contradicted += 1;
                let mut finding = Finding::new(place, text);
                // Only the claim on this commit is at issue.
                finding.at_base = vec![BaseMatch::NotThere; self.bases];
                out.finding(ROW, finding);
            }
            None => {
                self.open += 1;
                out.unresolved_item(ROW, place.gap(Reason::NotRecorded));
            }
        }
    }

    fn show(&self, out: &mut Answers<'_>) {
        out.completed_test(
            ROW,
            "claims",
            BTreeMap::from([
                ("proven", self.proven),
                ("contradicted", self.contradicted),
                ("open", self.open),
            ]),
        );
    }
}

fn label(step: &str) -> bool {
    !step.is_empty()
        && step.len() <= 256
        && step
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-@/+".contains(&b))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let change = view.change()?;
    let commit = change
        .commits
        .iter()
        .find(|c| change.head.as_ref().is_none_or(|head| *head == c.sha))
        .ok_or(Reason::NotRecorded)?;
    view.work().draw(3 * commit.message.len() as u64)?;
    let fields = |key| {
        trailers::find(&commit.message, key)
            .into_iter()
            .collect::<BTreeSet<_>>()
    };
    let checks = fields("Check-passed");
    let tests = fields("Test-fixed");
    let functions = fields("Function-removed");
    let count = checks.len() + tests.len() + functions.len();
    if count == 0 {
        return Err(Reason::NotRecorded);
    }
    out.looked(ROW, count as u64);
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    let bases = past.claim_bases.as_ref().map_err(|why| *why)?;
    if bases.is_empty() || bases.len() != view.bases()?.len() {
        return Err(Reason::NoMergeBase);
    }
    let head = past
        .states
        .iter()
        .find(|(name, _)| name == "HEAD")
        .map(|(_, tree)| tree)
        .ok_or(Reason::OtherTree)?;
    if past.states.iter().any(|(name, _)| name == "open files") {
        return Err(Reason::OtherTree);
    }
    let mut totals = Totals {
        bases: bases.len(),
        ..Totals::default()
    };
    if !functions.is_empty() {
        compare_functions(view, out, &mut totals, functions)?;
    }
    if !checks.is_empty() || !tests.is_empty() {
        let records = Records::read(view, past)?;
        for step in checks {
            let passed = records
                .passed(head, &step, "")
                .filter(|_| label(&step) && past.damaged == 0);
            let name = if passed.is_some() { &step } else { "check" };
            totals.record(
                out,
                Place::project().named(name),
                passed,
                "The check failed on the files in this commit.",
            );
        }
        for (index, claim) in tests.iter().enumerate() {
            let fixed = claim
                .split_once(' ')
                .filter(|(step, _)| label(step) && past.receipts.is_ok() && past.damaged == 0)
                .and_then(|(step, id)| Some((step, records.fixed(head, bases, step, id)?)));
            let name = fixed.map_or_else(
                || "test".to_owned(),
                |(step, _)| format!("{step} test {}", index + 1),
            );
            totals.record(
                out,
                Place::project().named(&name),
                fixed.map(|(_, ok)| ok),
                "The named test still failed on these files.",
            );
        }
    }
    totals.show(out);
    Ok(())
}

fn compare_functions(
    view: &View<'_>,
    out: &mut Answers<'_>,
    totals: &mut Totals,
    claims: BTreeSet<String>,
) -> Result<(), Reason> {
    let head = Definitions::read(view, view.head(), SideSet::HEAD)?;
    let bases = view
        .bases()?
        .iter()
        .enumerate()
        .map(|(i, base)| Definitions::read(view, base, SideSet::base(i)))
        .collect::<Result<Vec<_>, _>>()?;
    for claim in claims {
        let result = claim
            .rsplit_once(' ')
            .and_then(|(file, name)| head.removed(&bases, Path::new(file), name));
        let (place, proof) =
            result.map_or((Place::project(), None), |(place, ok)| (place, Some(ok)));
        totals.record(out, place, proof, "This function is still declared here.");
    }
    Ok(())
}
