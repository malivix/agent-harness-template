//! `judge`: from what a unit said and what was read to an outcome.
//!
//! The rules follow from one thought: a doubt must end in silence or in "unknown", never in a
//! false alarm and never in a pass.

mod base;
mod gaps;

use super::{
    BaseCoverage, BaseValue, Bound, Claim, Coverage, Finding, Gap, LinkCount, LooksAt, Measurement,
    Newness, Origin, Outcome, Reason, Rests, RowAnswers, SideCoverage,
};
use base::{base_values, newness};
use gaps::{SideGaps, SortedGaps};

/// Judges one row.
///
/// | Claim | It said | All read, links clear | Something unread or unclear |
/// | --- | --- | --- | --- |
/// | presence | findings | found, exact | found, at least |
/// | presence | nothing | clear | unknown |
/// | absence | findings | found | without the doubtful ones; unknown when a file is unread or a link leads nowhere |
/// | absence | nothing | clear | unknown |
/// | value | values | found | "at least" for a count, else unknown |
/// | value | only values of other places | unchanged | unknown |
/// | any | it did not say that it looked | unknown | unknown |
///
/// "All" is the head. For a row that looks at both sides it is every merge base as well: the
/// file that was not read there can hold what is gone now. `looks_at` has no meaning for a value,
/// which carries its own base values.
///
/// When nothing was expected, or everything was read and held nothing to look at, the outcome is
/// [`Outcome::NotHere`] and not a pass.
#[must_use]
pub fn judge(claim: Claim, looks_at: LooksAt, answers: RowAnswers, coverage: &Coverage) -> Outcome {
    let fault = answers.base_fault.map(BaseCoverage::Unknown);
    let case = Case {
        claim,
        looks_at: if claim == Claim::Value {
            LooksAt::Head
        } else {
            looks_at
        },
        head: &coverage.head,
        bases: fault.as_ref().unwrap_or(&coverage.bases),
        origin: coverage.origin,
        has_gap: !answers.gaps.is_empty(),
    };
    if answers.is_silent() && case.is_empty() {
        return Outcome::NotHere;
    }
    let mut open = case.head.gaps().to_vec();
    open.extend(answers.gaps);
    open.extend(case.sides().iter().flat_map(SideCoverage::gaps).cloned());
    let Some(examined) = answers.examined else {
        // What is missing for the whole row, such as its tool, says why the unit was silent.
        let is_explained = open.iter().any(|gap| gap.path.as_os_str().is_empty());
        let silent: &[Reason] = if is_explained {
            &[]
        } else {
            &[Reason::NotReported]
        };
        return case.unknown(open, silent);
    };
    // Only the engine can mix them up. The row then has no answer.
    let is_mixed = match claim {
        Claim::Presence | Claim::Absence => !answers.values.is_empty(),
        Claim::Value => !answers.findings.is_empty(),
    };
    if is_mixed {
        return case.unknown(open, &[Reason::NotReported]);
    }
    match claim {
        Claim::Presence | Claim::Absence => case.findings(answers.findings, open, examined),
        Claim::Value if answers.values.is_empty() => {
            case.without_value(open, examined, answers.others)
        }
        Claim::Value => case.values(answers.values, open),
    }
}

/// What holds for the whole row.
struct Case<'a> {
    claim: Claim,
    looks_at: LooksAt,
    head: &'a SideCoverage,
    bases: &'a BaseCoverage,
    origin: Origin,
    /// The unit itself named a gap.
    has_gap: bool,
}

impl Case<'_> {
    /// The merge bases that a finding needs. Empty for a row that looks at the head.
    fn sides(&self) -> &[SideCoverage] {
        match (self.looks_at, self.bases) {
            (LooksAt::Both, BaseCoverage::Known(sides)) => sides,
            _ => &[],
        }
    }

    /// Nothing was expected on any side that the row looks at.
    fn is_empty(&self) -> bool {
        self.head.is_empty()
            && (self.looks_at == LooksAt::Head
                || (!self.sides().is_empty() && self.sides().iter().all(SideCoverage::is_empty)))
    }

    /// The head was read in full.
    fn is_read(&self) -> bool {
        self.head.is_read() && !self.has_gap
    }

    /// Every side that the row looks at was read and linked.
    fn is_whole(&self) -> bool {
        let sides = self.sides();
        self.is_read()
            && self.head.is_linked()
            && self.base_fault().is_none()
            && sides.iter().all(SideCoverage::is_whole)
            && self.has_scope()
    }

    /// One of the sides has something to answer for. Without that nobody knows what was to be
    /// read.
    fn has_scope(&self) -> bool {
        self.head.has_scope() || self.sides().iter().any(SideCoverage::has_scope)
    }

    /// Why there is no base to look at, for a row that needs one.
    fn base_fault(&self) -> Option<Reason> {
        match (self.looks_at, self.bases) {
            (LooksAt::Head, _) => None,
            (LooksAt::Both, BaseCoverage::Unknown(reason)) => Some(*reason),
            (LooksAt::Both, BaseCoverage::NotNeeded) => Some(Reason::UndeclaredFact),
            (LooksAt::Both, BaseCoverage::Known(sides)) => {
                sides.is_empty().then_some(Reason::NoMergeBase)
            }
        }
    }

    /// The reason is in the gaps, or it is one of these.
    fn unknown(&self, mut open: Vec<Gap>, more: &[Reason]) -> Outcome {
        let mut why: Vec<Reason> = open.iter().map(|gap| gap.reason).collect();
        why.extend(more);
        why.extend(self.base_fault());
        if !self.head.is_linked() || !self.sides().iter().all(SideCoverage::is_linked) {
            why.push(Reason::UnclearLink);
        }
        // A file is missing, and nobody said why.
        if why.is_empty() {
            why.push(Reason::PartUnread);
        }
        why.sort_unstable();
        why.dedup();
        // The unit and its coverage name one missing tool each.
        open.dedup();
        Outcome::Unknown {
            why,
            open,
            origin: self.origin,
        }
    }

    /// Nothing was found and nothing is in doubt.
    fn nothing(&self, examined: u64) -> Outcome {
        if examined == 0 {
            return Outcome::NotHere;
        }
        Outcome::Clear {
            examined,
            origin: self.origin,
        }
    }

    fn findings(&self, findings: Vec<Finding>, mut open: Vec<Gap>, examined: u64) -> Outcome {
        let (sure, doubtful): (Vec<_>, Vec<_>) = findings
            .into_iter()
            .partition(|finding| is_sure(self.claim, finding.links));
        let has_doubt = !doubtful.is_empty();
        open.extend(
            doubtful
                .iter()
                .map(|finding| finding.place.gap(Reason::UnclearLink)),
        );
        // The only user can stand in the file that was not read, or behind a link that leads
        // nowhere. A doubtful link counts for its own finding.
        let can_hide = !self.is_read() || !self.has_scope() || self.head.has_missing_link();
        let is_lost = self.claim == Claim::Absence && can_hide;
        if is_lost || (sure.is_empty() && (has_doubt || !self.is_whole())) {
            return self.unknown(open, &[]);
        }
        if sure.is_empty() {
            return self.nothing(examined);
        }
        let bound = if self.is_whole() && !has_doubt {
            Bound::Exact
        } else {
            Bound::AtLeast
        };
        let rows = sure
            .into_iter()
            .map(|finding| {
                let newness = newness(self.claim, &finding, self.bases);
                (finding, newness)
            })
            .collect();
        Outcome::Found {
            rows,
            bound,
            open,
            origin: self.origin,
        }
    }

    /// A value row that gave no value of its own.
    fn without_value(&self, open: Vec<Gap>, examined: u64, others: u64) -> Outcome {
        if !self.is_whole() {
            // The value that changed can stand in what was not read.
            return self.unknown(open, &[]);
        }
        match (examined, others) {
            (0, 0) => Outcome::NotHere,
            (_, 0) => self.unknown(open, &[Reason::NotReported]),
            _ => Outcome::Unchanged {
                others,
                origin: self.origin,
            },
        }
    }

    fn values(&self, values: Vec<Measurement>, mut open: Vec<Gap>) -> Outcome {
        let known = open.clone();
        let gaps = SortedGaps::new(&known);
        let bases = SideGaps::of(self.bases);
        let mut bound = Bound::Exact;
        let mut rows = Vec::with_capacity(values.len());
        for value in values {
            match self.value(value, &gaps, &bases) {
                Ok(finding) => {
                    bound = bound.join(finding.sides.head.bound);
                    rows.push((finding, Newness::NotAsked));
                }
                Err(gap) => open.push(gap),
            }
        }
        if rows.is_empty() {
            return self.unknown(open, &[]);
        }
        Outcome::Found {
            rows,
            bound,
            open,
            origin: self.origin,
        }
    }

    /// The value with the bounds that its scope allows, or the gap that is left of it.
    fn value(
        &self,
        measured: Measurement,
        gaps: &SortedGaps<'_>,
        bases: &[SideGaps<'_>],
    ) -> Result<Finding, Gap> {
        let Measurement {
            place,
            mut sides,
            rests,
        } = measured;
        if !sides.head.amount.is_defined() {
            return Err(place.gap(Reason::Undefined));
        }
        let is_whole = match rests {
            Rests::OnScope => self.is_whole(),
            Rests::OnPlace => !gaps.touch(place.path.as_ref(), place.lines),
        };
        if !is_whole {
            sides.head = sides
                .head
                .with_part_missing()
                .ok_or_else(|| place.gap(Reason::PartUnread))?;
        }
        sides.bases = match self.bases {
            BaseCoverage::NotNeeded => sides.bases,
            BaseCoverage::Unknown(reason) => vec![BaseValue::Unknown(*reason)],
            BaseCoverage::Known(_) => base_values(sides.bases, bases, &place, rests),
        };
        Ok(Finding {
            sides,
            ..Finding::new(place, "")
        })
    }
}

/// A presence row may use certain links only. An absence row counts a doubtful user as a user.
fn is_sure(claim: Claim, links: LinkCount) -> bool {
    match claim {
        Claim::Presence | Claim::Value => links.is_clear(),
        Claim::Absence => links.is_empty(),
    }
}

#[cfg(test)]
mod tests;
