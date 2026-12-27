//! The row `commit-form`: the written rules for a commit, for each commit of the change.

use super::settings;
use crate::checks::commits::commit_findings;
use crate::engine::answer::{Finding, Gap, Place, Reason};
use crate::engine::facts::ObjectId;
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("commit-form");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let history = view.history().map_err(Gap::whole)?;
    let commits = &view.change().map_err(Gap::whole)?.commits;
    let rules = settings(view)?.commits;
    out.looked(ROW, commits.len() as u64);
    // The history knows where a clone is cut, and the change has the messages. Both must speak of
    // the same commits.
    let mut read: Vec<Option<ObjectId>> = commits
        .iter()
        .map(|commit| ObjectId::parse(&commit.sha))
        .collect();
    let mut expected: Vec<Option<ObjectId>> = history
        .commits
        .iter()
        .map(|commit| Some(commit.id))
        .collect();
    read.sort_unstable();
    expected.sort_unstable();
    if read != expected {
        out.unknown(ROW, Gap::whole(Reason::PartUnread));
    }
    for commit in commits {
        for found in commit_findings(commit, &rules) {
            out.finding(ROW, Finding::new(Place::project(), found.message));
        }
    }
    Ok(())
}
