//! The `Evidence` type.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{EvidenceFact, LeftOut, OldReports, Request};
use crate::engine::BitSet;
use crate::engine::answer::{BaseCoverage, Coverage, LinkCount, Origin, Reason, SideCoverage};
use crate::measures::{LimitKind, Row};

/// The answer of an adapter. Every field is needed, so an answer that was cut is none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// The version of this form: 1.
    pub format: u32,
    /// The name of the request.
    pub request: String,
    /// The SHA-256 of the file of the request.
    pub request_hash: String,
    /// The adapter.
    pub adapter: String,
    /// The tool behind it.
    pub tool: String,
    /// Its version.
    pub tool_version: String,
    /// The Git tree of the files that the adapter saw.
    pub tree: String,
    /// For each row the items that it looked at. One item can belong to several rows, and a tool
    /// can fail for one of them only.
    pub done: BTreeMap<String, Vec<String>>,
    /// For each row the items that the engine did not know.
    pub more_items: BTreeMap<String, Vec<String>>,
    /// Items that it did not look at.
    pub left_out: Vec<LeftOut>,
    /// What it saw.
    pub facts: Vec<EvidenceFact>,
    /// What it saw in each probe, by its name.
    pub probe_facts: BTreeMap<String, Vec<EvidenceFact>>,
    /// It came to its end.
    pub complete: bool,
}

impl Evidence {
    /// The largest answer, in bytes.
    pub const BYTES: u64 = 64 << 20;

    /// An answer to `request` that says nothing yet. The tree is the one that was asked about: an
    /// adapter calls this only after it has seen to that. The hash is filled in by
    /// [`Request::serve`].
    #[must_use]
    pub fn begin(request: &Request, tool: &str, tool_version: &str) -> Self {
        Self {
            format: 1,
            request: request.id.clone(),
            request_hash: String::new(),
            adapter: request.adapter.clone(),
            tool: tool.to_owned(),
            tool_version: tool_version.to_owned(),
            tree: request.tree.clone(),
            done: BTreeMap::new(),
            more_items: BTreeMap::new(),
            left_out: Vec::new(),
            facts: Vec::new(),
            probe_facts: BTreeMap::new(),
            complete: true,
        }
    }

    /// An answer in which every row is unknown for `reason`: what counts when there is no
    /// answer that can be believed.
    #[must_use]
    pub fn refused(request: &Request, reason: Reason) -> Self {
        let mut evidence = Self::begin(request, "", "");
        let rows = request.rows.iter();
        evidence.left_out = rows
            .map(|row| LeftOut::new(row, LeftOut::WHOLE_ROW, reason))
            .collect();
        evidence
    }

    /// Reads an answer and checks that it is whole and belongs to `request`, whose file has the
    /// SHA-256 `request_hash`. Probes are judged by [`failed_rows`](super::failed_rows).
    ///
    /// # Errors
    ///
    /// [`Reason::ReportCut`], [`Reason::OtherTree`], [`Reason::NotReported`] for no answer or one
    /// to another request, [`Reason::UnknownForm`] or [`Reason::TooLarge`].
    pub fn parse(text: &[u8], request: &Request, request_hash: &str) -> Result<Self, Reason> {
        if text.len() as u64 > Self::BYTES {
            return Err(Reason::TooLarge);
        }
        if text.trim_ascii().is_empty() {
            return Err(Reason::NotReported);
        }
        let answer: Self = serde_json::from_slice(text).map_err(|error| {
            if error.is_eof() {
                Reason::ReportCut
            } else {
                Reason::UnknownForm
            }
        })?;
        if !answer.complete {
            return Err(Reason::ReportCut);
        }
        if answer.format != 1 {
            return Err(Reason::UnknownForm);
        }
        let is_ours = answer.request == request.id
            && answer.request_hash == request_hash
            && answer.adapter == request.adapter;
        if !is_ours || !answer.names_only_what_was_asked(request) {
            return Err(Reason::NotReported);
        }
        if answer.tree != request.tree {
            return Err(Reason::OtherTree);
        }
        Ok(answer)
    }

    /// True when a check of this run gave it by itself and it speaks for `row`. Nobody asked for it,
    /// so it has no request.
    #[must_use]
    pub fn is_offered_for(&self, row: &str) -> bool {
        self.request.is_empty()
            && (self.done.contains_key(row) || self.left_out_of(row).next().is_some())
    }

    /// The facts of one row.
    pub fn facts_of<'a>(&'a self, row: &'a str) -> impl Iterator<Item = &'a EvidenceFact> {
        self.facts.iter().filter(move |fact| fact.row == row)
    }

    /// The items of one row that were left out.
    pub fn left_out_of<'a>(&'a self, row: &'a str) -> impl Iterator<Item = &'a LeftOut> {
        self.left_out.iter().filter(move |item| item.row == row)
    }

    /// What this answer covers for one row. The base was read when each fact brings its value
    /// there; a fact without one makes the base unknown and leaves the head as it is. A row with a
    /// limit that does not compare needs no base: what is beyond that limit is a finding.
    ///
    /// The items that were left out are expected and not read. The unit names them as gaps.
    #[must_use]
    pub fn coverage(&self, row: &Row) -> Coverage {
        self.item_coverage(row, None)
    }

    /// The build reader validates one result per expected base, including
    /// individual gaps and multi-base histories which lack a scalar value.
    pub(crate) fn comparison_coverage(&self, row: &Row, count: Result<usize, Reason>) -> Coverage {
        self.item_coverage(row, Some(count))
    }
    fn item_coverage(&self, row: &Row, history: Option<Result<usize, Reason>>) -> Coverage {
        let limit = row.text.limit.kind;
        let row = row.id.0;
        let done = self.done.get(row).map_or(0, Vec::len);
        let left = self.left_out_of(row).count();
        let first = |count: usize| {
            let mut set = BitSet::default();
            (0..u32::try_from(count).unwrap_or(u32::MAX)).for_each(|item| {
                set.insert(item);
            });
            set
        };
        let side = SideCoverage::new(
            first(done.saturating_add(left)),
            first(done),
            Vec::new(),
            LinkCount::default(),
        );
        let bases = if let Some(count) = history {
            match count {
                Ok(n @ 1..=4) => BaseCoverage::Known(vec![side.clone(); n]),
                Ok(0) => BaseCoverage::Unknown(Reason::NoMergeBase),
                Ok(_) => BaseCoverage::Unknown(Reason::TooManyBases),
                Err(why) => BaseCoverage::Unknown(why),
            }
        // Handoff totals describe this test alone. Their trend has no
        // calibrated step and makes no claim about the merge base.
        } else if matches!(row, "scorecard" | "sync-pair-coverage")
            || matches!(
                limit,
                LimitKind::Fixed | LimitKind::Declared | LimitKind::Each
            )
        {
            BaseCoverage::NotNeeded
        } else if self.facts_of(row).all(|fact| fact.base.is_some()) {
            BaseCoverage::Known(vec![side.clone()])
        } else {
            BaseCoverage::Unknown(Reason::NoBaseReport)
        };
        Coverage::new(side, bases, Origin::Fresh)
    }

    /// Turns every contradiction of a whole answer into a gap of its row, and empties the rows in
    /// `refused`. What is left can be given to a unit.
    ///
    /// | The answer | The row |
    /// | --- | --- |
    /// | an item of the request is neither done nor left out | has a gap |
    /// | an item is done and left out | it is left out |
    /// | an item is done that nobody asked for and that is not among the new ones | has a gap |
    /// | a fact is about an item that was not looked at | keeps the fact and has a gap |
    /// | nothing is said about the row | has a gap |
    #[must_use]
    pub fn checked(mut self, request: &Request, refused: &[(String, Reason)]) -> Self {
        for row in &request.rows {
            if let Some((_, reason)) = refused.iter().find(|(name, _)| name == row) {
                self.done.remove(row);
                self.facts.retain(|fact| fact.row != *row);
                self.left_out.retain(|item| item.row != *row);
                let whole = LeftOut::new(row, LeftOut::WHOLE_ROW, *reason);
                self.left_out.push(whole);
            } else {
                self.check_row(row, request.items.get(row).map_or(&[], Vec::as_slice));
            }
        }
        if request.bases.len() != 1 {
            // One value cannot speak for several bases, and without one there is nothing to be
            // compared with.
            self.facts.iter_mut().for_each(|fact| fact.base = None);
        }
        self
    }

    /// Leaves out the reports that no step of this run wrote, whatever the adapter says about
    /// them. One of the merge base alone takes only the comparison away.
    pub fn forget(&mut self, request: &Request, old: &OldReports) {
        for (row, items) in &request.items {
            for item in items.iter().filter(|item| old.head.contains(item)) {
                if let Some(done) = self.done.get_mut(row) {
                    done.retain(|own| own != item);
                }
                self.facts
                    .retain(|fact| fact.row != *row || fact.item != *item);
                self.left_out
                    .retain(|own| own.row != *row || own.item != *item);
                self.left_out
                    .push(LeftOut::new(row, item, Reason::OldReport));
            }
        }
        for fact in &mut self.facts {
            if old.base.contains(&fact.item) {
                fact.base = None;
            }
        }
    }

    fn check_row(&mut self, row: &str, asked: &[String]) {
        let mut done = self.done.remove(row).unwrap_or_default();
        let more = self.more_items.get(row).map_or(&[][..], Vec::as_slice);
        let left: HashSet<&str> = self.left_out_of(row).map(|out| &*out.item).collect();
        let known: HashSet<&str> = asked.iter().chain(more).map(String::as_str).collect();
        done.sort_unstable();
        done.dedup();
        let mut wrong: Vec<&str> = Vec::new();
        wrong.extend(
            done.iter()
                .map(String::as_str)
                .filter(|item| !known.contains(item)),
        );
        {
            let looked_at: HashSet<&str> = done.iter().map(String::as_str).collect();
            let is_open = |item: &&str| !looked_at.contains(item) && !left.contains(item);
            wrong.extend(known.iter().copied().filter(is_open));
            wrong.extend(self.facts_of(row).map(|fact| &*fact.item).filter(is_open));
        }
        if done.is_empty() && left.is_empty() && wrong.is_empty() {
            wrong.push(LeftOut::WHOLE_ROW);
        }
        wrong.sort_unstable();
        wrong.dedup();
        let new: Vec<LeftOut> = wrong
            .iter()
            .map(|item| LeftOut::new(row, item, Reason::NotReported))
            .collect();
        let open: HashSet<&str> = left.iter().chain(&wrong).copied().collect();
        let done = done.iter().filter(|item| !open.contains(&***item));
        let done = done.cloned().collect();
        self.done.insert(row.to_owned(), done);
        self.left_out.extend(new);
    }

    /// No row and no probe that is not in the request.
    fn names_only_what_was_asked(&self, request: &Request) -> bool {
        let rows: HashSet<&str> = request.rows.iter().map(String::as_str).collect();
        let probes: HashSet<&str> = request.probes.iter().map(|probe| &*probe.id).collect();
        let lists = self.done.keys().chain(self.more_items.keys());
        let left = self.left_out.iter().map(|item| &item.row);
        let facts = self.facts.iter().chain(self.probe_facts.values().flatten());
        lists
            .chain(left)
            .chain(facts.map(|fact| &fact.row))
            .all(|row| rows.contains(&**row))
            && self.probe_facts.keys().all(|id| probes.contains(&**id))
    }
}
