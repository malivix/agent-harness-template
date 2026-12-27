//! The row `commit-form`: the written rules for a commit, for each commit of the change.
//!
//! They count where the project has settings of the harness, or where its commits before the change
//! mostly keep these rules. Elsewhere nobody agreed on it.

use std::path::Path;

use super::{file_at, settings};
use crate::checks::commits::commit_findings;
use crate::commit_message;
use crate::config::project::{self, Commits};
use crate::engine::answer::{Finding, Gap, Place, Reason};
use crate::engine::facts::{ObjectId, SideSet};
use crate::engine::headers_before;
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("commit-form");

/// How many commits before the change show whether the project keeps the rules.
const PAST: usize = 100;

/// How many of 100 must keep them all, the length too.
const USED: usize = 80;

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let history = view.history().map_err(Gap::whole)?;
    let commits = &view.change().map_err(Gap::whole)?.commits;
    let rules = settings(view)?.commits;
    if !uses_the_form(view, &rules).map_err(Gap::whole)? {
        return Ok(());
    }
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

fn uses_the_form(view: &View<'_>, rules: &Commits) -> Result<bool, Reason> {
    if file_at(view, Path::new(project::FILE), SideSet::base(0)).is_some() {
        return Ok(true);
    }
    let headers = headers_before(view.sources(), PAST, view.work())?;
    let all = headers.iter();
    let own = all.filter(|header| commit_message::check_with(header, rules).is_empty());
    Ok(own.count() * 100 >= headers.len() * USED)
}
