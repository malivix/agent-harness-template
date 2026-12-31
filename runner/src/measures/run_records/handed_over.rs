//! Whether the state that somebody hands over is the one that was checked and reviewed. Nobody
//! records a handover, so there is no share of the false ones.

use crate::engine::answer::{Finding, Place, Reason};
use crate::ledger::Entry;
use crate::measures::{Answers, MeasureId, PastRuns, View};

pub(super) const DONE: MeasureId = MeasureId("false-done-rate");
pub(super) const REVIEW: MeasureId = MeasureId("independent-review");

/// True for a run of all checks of its tier in which none failed.
fn is_green(run: &Entry) -> bool {
    let mut ends = run.steps.iter().map(|(_, end)| end.as_str());
    run.wall_ms.is_some()
        && !run.steps.is_empty()
        && ends.all(|end| end != "fail" && end != "unknown")
}

fn runs_of<'a>(past: &'a PastRuns, tree: &'a str) -> impl Iterator<Item = &'a Entry> {
    let runs = past.runs.iter();
    runs.filter(move |run| run.tree.as_deref() == Some(tree))
}

/// The states that no green run is about.
pub(super) fn done(_: &View<'_>, past: &PastRuns, out: &mut Answers<'_>) -> Result<(), Reason> {
    if past.states.is_empty() {
        return Err(Reason::Unreadable);
    }
    for (name, tree) in &past.states {
        out.looked(DONE, 1);
        let is_checked =
            runs_of(past, tree).any(|run| matches!(&*run.check, "fast" | "full") && is_green(run));
        if !is_checked {
            let text = "no green run of all checks had these files";
            let text = match past.damaged {
                0 => text.to_owned(),
                count => format!("{text}; {count} damaged lines of the ledger may be one"),
            };
            out.finding(DONE, Finding::new(Place::project().named(name), text));
        }
    }
    Ok(())
}

/// The state that somebody else has not reviewed. Only the commit counts: nobody can review open
/// edits that still change.
pub(super) fn review(_: &View<'_>, past: &PastRuns, out: &mut Answers<'_>) -> Result<(), Reason> {
    if past.reviews.is_empty() {
        return Err(Reason::NoReview);
    }
    let (name, tree) = past.states.first().ok_or(Reason::Unreadable)?;
    out.looked(REVIEW, 1);
    let mut reviews = past
        .reviews
        .iter()
        .filter(|(own, _)| own == tree)
        .peekable();
    let text = if reviews.peek().is_none() {
        "the reviews on record are about other files"
    } else {
        // Who checked these files first has written them.
        let author = runs_of(past, tree)
            .next()
            .and_then(|run| run.session.as_deref());
        let author = author.ok_or(Reason::NotRecorded)?;
        let sessions: Vec<&str> = reviews.filter_map(|(_, own)| own.as_deref()).collect();
        if sessions.iter().any(|own| *own != author) {
            return Ok(());
        }
        if sessions.is_empty() {
            return Err(Reason::NotRecorded);
        }
        "the session that wrote these files has reviewed them"
    };
    out.finding(REVIEW, Finding::new(Place::project().named(name), text));
    Ok(())
}
