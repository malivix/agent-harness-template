//! What the answer of a row rests on, from the scope of the row.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::engine::answer::{
    BaseCoverage, Claim, Coverage, Gap, LinkCount, Origin, Reason, SideCoverage,
};
use crate::engine::facts::{FactGroup, FactSet, SideSet};
use crate::engine::{BitSet, CallLinks, Limits, NameUses, Project, Work};
use crate::formats::FormatKind;
use crate::measures::history::OF_YEAR;
use crate::measures::{Row, RowReport, Scope, ViewParts};

/// Nobody looked at anything.
pub(super) fn nothing(why: Reason) -> Coverage {
    let side = SideCoverage::of_run(vec![Gap::whole(why)]);
    Coverage::new(side, BaseCoverage::Unknown(why), Origin::Fresh)
}

/// Makes the coverage of each row.
pub(super) struct Scopes<'a> {
    parts: &'a ViewParts<'a>,
    limits: &'a Limits,
    /// The files at a path of the change, old ones too. Each row asks about each file.
    changed: BitSet,
}

impl<'a> Scopes<'a> {
    pub(super) fn new(parts: &'a ViewParts<'a>, limits: &'a Limits) -> Self {
        let files = &parts.reading.sources.change.files;
        let paths = files
            .iter()
            .flat_map(|file| [Some(&file.path), file.old_path.as_ref()]);
        let paths: BTreeSet<&Path> = paths.flatten().map(|path| &**path).collect();
        let all = parts.reading.sources.numbered();
        let changed = all.filter(|(_, file)| paths.contains(&*file.path));
        Self {
            parts,
            limits,
            changed: changed.map(|(id, _)| id.0).collect(),
        }
    }

    pub(super) fn of(&self, row: &Row, report: &RowReport) -> Coverage {
        // Some units join reports to source records. Include unread files in
        // their coverage even if the adapter answered every requested item.
        if row.text.scope == Scope::Evidence
            && (matches!(row.id.0, "scorecard" | "slsa-level" | "cvss" | "epss")
                || !matches!(row.unit.0, "outside_lists" | "licences" | "counted_copy"))
        {
            // The unit asks the adapter that has its name.
            let mut all = self.parts.evidence.iter();
            let own = all.find(|evidence| evidence.adapter == row.unit.0);
            return own.map_or_else(
                || nothing(Reason::ToolAbsent),
                |own| {
                    if compares_reports(row)
                        && let Ok(bases) = &self.parts.reading.sources.change.bases
                        && !bases.is_empty()
                    {
                        own.comparison_coverage(row, Ok(bases.len()))
                    } else if row.unit.0 == "named_tests"
                        || matches!(
                            row.id.0,
                            "slsa-level"
                                | "cvss"
                                | "builds-per-target"
                                | "reproducible-build"
                                | "undeclared-build-inputs"
                                | "setup-idempotence"
                                | "destroyed-stateful-parts"
                                | "infrastructure-drift"
                        )
                    {
                        let count = self
                            .parts
                            .base_declared
                            .map(<[crate::config::declared::Declared]>::len);
                        own.comparison_coverage(row, count)
                    } else {
                        own.coverage(row)
                    }
                },
            );
        }
        let reading = self.parts.reading;
        let head = self.side(row, report, SideSet::HEAD, &reading.head);
        let bases = if row.facts.has(FactGroup::Base) {
            match &reading.bases {
                Err(reason) => BaseCoverage::Unknown(*reason),
                Ok(bases) => {
                    let sides = bases.iter().enumerate();
                    let sides =
                        sides.map(|(at, base)| self.side(row, report, SideSet::base(at), base));
                    BaseCoverage::Known(sides.collect())
                }
            }
        } else {
            BaseCoverage::NotNeeded
        };
        // Only commits come from the store, and `History::origin` says so.
        let commits = if OF_YEAR.contains(&row.id.0) {
            self.parts.year
        } else {
            self.parts.history
        };
        let origin = match commits {
            Ok(history) if row.facts.has(FactGroup::History) => history.origin,
            _ => Origin::Fresh,
        };
        Coverage::new(head, bases, origin)
    }

    fn side(
        &self,
        row: &Row,
        report: &RowReport,
        side: SideSet,
        project: &Project,
    ) -> SideCoverage {
        match row.text.scope {
            // What a unit wants to read and cannot read, it names itself. A file that appeared
            // during the run is the one thing that it does not see.
            Scope::Run | Scope::Declared => {
                SideCoverage::of_run(self.parts.reading.gaps.list.clone())
            }
            // `of` has answered for the items of an adapter.
            Scope::Evidence | Scope::Change | Scope::Users | Scope::Project => {
                self.files(row, report, side, project)
            }
        }
    }

    fn files(
        &self,
        row: &Row,
        report: &RowReport,
        side: SideSet,
        project: &Project,
    ) -> SideCoverage {
        let reading = self.parts.reading;
        let set = &reading.sources;
        let mut gaps: Vec<Gap> = set.gaps.iter().chain(&reading.gaps.list).cloned().collect();
        // A submodule that the change left alone hides nothing in the change. For a row on more than
        // that it is a doubt, and an old one: `View::list_gaps` does not have it.
        if row.text.scope != Scope::Change {
            gaps.extend(set.modules.iter().cloned());
        }
        let near = match row.text.scope {
            Scope::Users => self.neighbours(side, project).unwrap_or_else(|reason| {
                gaps.push(Gap::whole(reason));
                BitSet::default()
            }),
            Scope::Change | Scope::Project | Scope::Evidence | Scope::Run | Scope::Declared => {
                BitSet::default()
            }
        };
        let mut expected = BitSet::default();
        for (id, file) in set.numbered() {
            // A table recording selects one product function by name. Even a
            // suite-only change needs the whole source index to prove uniqueness.
            let is_in_scope = row.text.scope == Scope::Project
                // The proof inventory covers every declaration, including
                // those in Rust files that the change left untouched.
                || row.id.0 == "honest-proof"
                || (row.id.0 == "state-transition-coverage"
                    && file.class == crate::engine::facts::PathClass::Product)
                || near.contains(id.0)
                || self.changed.contains(id.0);
            // A file that a tool wrote can hold the only user of an item.
            let counts = file.class.may_get_finding() || row.text.claim == Claim::Absence;
            // A file in a language that the row does not read holds nothing for it.
            let is_read = file.language.is_some_and(|language| row.reads(language));
            let is_source = file.side.has(side) && is_read;
            // A link that the change left alone hides nothing.
            let is_empty = file.look.is_link() && !self.changed.contains(id.0);
            if is_source && is_in_scope && counts && !is_empty {
                expected.insert(id.0);
            }
        }
        let mut read = BitSet::default();
        // A setting can be the only input. A successful parse cannot excuse a
        // language gap or a later failed file read.
        for &(seen, id) in &report.inputs {
            if seen == side
                && set
                    .file(id)
                    .is_some_and(|file| file.side.has(side) && file.language.is_none())
            {
                expected.insert(id.0);
                read.insert(id.0);
            }
        }
        if row.facts.has(FactGroup::Documents) {
            self.documents(row, side, (&mut expected, &mut read), &mut gaps);
        }
        for record in project.records() {
            if expected.contains(record.file.0) {
                read.insert(record.file.0);
                gaps.extend(record.gaps.iter().cloned());
            }
        }
        for (id, gap) in &reading.gaps.files {
            if expected.contains(id.0) {
                read.remove(id.0);
                gaps.push(gap.clone());
            }
        }
        let links = self.links(row, project, &mut gaps);
        // A verified sample comparison can be the only input on a data-only change.
        // Preserve every source gap and never replace coverage of a changed script.
        if row.id.0 == "test-data-leakage"
            && !report.test_runs.is_empty()
            && expected.is_empty()
            && links.is_clear()
        {
            return SideCoverage::of_run(gaps);
        }
        SideCoverage::new(expected, read, gaps, links)
    }

    /// The documents in the scope of a row that reads them. No record stands for one.
    fn documents(
        &self,
        row: &Row,
        side: SideSet,
        (expected, read): (&mut BitSet, &mut BitSet),
        gaps: &mut Vec<Gap>,
    ) {
        let bases = self.parts.base_formats.into_iter().flatten().enumerate();
        let mut bases = bases.filter(|(at, _)| side == SideSet::base(*at));
        let formats = match self.parts.formats {
            Ok(formats) if side == SideSet::HEAD => Some(formats),
            _ => bases.next().map(|(_, formats)| formats),
        };
        let gaps_of = formats.into_iter().flat_map(|formats| &formats.gaps);
        let unread: BTreeMap<&Path, &Gap> = gaps_of.map(|gap| (&*gap.path, gap)).collect();
        for (id, file) in self.parts.reading.sources.numbered() {
            let is_document = FormatKind::of(&file.path) == Some(FormatKind::Document);
            let is_in_scope = row.text.scope == Scope::Project || self.changed.contains(id.0);
            let is_own = file.side.has(side) && file.class.may_get_finding();
            if !(is_document && is_in_scope && is_own) {
                continue;
            }
            expected.insert(id.0);
            match unread.get(&*file.path) {
                Some(gap) => gaps.push((*gap).clone()),
                None if formats.is_some() => _ = read.insert(id.0),
                None => {}
            }
        }
    }

    /// The changed files and those that import them or are imported by them.
    fn neighbours(&self, side: SideSet, project: &Project) -> Result<BitSet, Reason> {
        let set = &self.parts.reading.sources;
        let changed: BitSet = set
            .numbered()
            .filter(|(id, file)| file.side.has(side) && self.changed.contains(id.0))
            .map(|(id, _)| id.0)
            .collect();
        let mut near = changed.clone();
        for edge in &project.imports(&self.work())?.edges {
            if changed.contains(edge.from.0) {
                near.insert(edge.to.0);
            }
            if changed.contains(edge.to.0) {
                near.insert(edge.from.0);
            }
        }
        Ok(near)
    }

    /// The links that no target fits, for a row that rests on links.
    fn links(&self, row: &Row, project: &Project, gaps: &mut Vec<Gap>) -> LinkCount {
        let mut count = LinkCount::default();
        if row.facts.has(FactGroup::Imports) {
            match project.imports(&self.work()) {
                Ok(graph) => {
                    let own = graph.unresolved.iter().filter(|own| {
                        let record = project.record(own.from);
                        record.is_some_and(|record| row.reads(record.language))
                    });
                    count.missing = own.count() as u64;
                }
                Err(reason) => gaps.push(Gap::whole(reason)),
            }
        }
        if row.facts.has(FactGroup::Links) {
            let uses = project.uses(&self.work()).map(NameUses::count);
            let calls = project.links(&self.work()).map(CallLinks::count);
            for own in [uses, calls] {
                match own {
                    Ok(own) => {
                        count.certain += own.certain;
                        count.doubtful += own.doubtful;
                        count.missing += own.missing;
                    }
                    Err(reason) => gaps.push(Gap::whole(reason)),
                }
            }
        }
        count
    }

    /// The join has steps of its own, so this only carries the deadline.
    fn work(&self) -> Work {
        let facts = FactSet::of(&[FactGroup::Imports, FactGroup::Links]);
        Work::new(0, self.limits.deadline, facts)
    }
}

fn compares_reports(row: &Row) -> bool {
    matches!(
        row.id.0,
        "constraint-coverage"
            | "target-size"
            | "web-vitals"
            | "lighthouse-score"
            | "flashing"
            | "visual-difference"
            | "keystroke-model"
            | "new-accessibility-findings"
            | "keyboard-tasks"
            | "broken-data-rules"
            | "consumer-lag-slope"
            | "laplace-trend"
            | "exponential-growth-models"
            | "log-power-growth-models"
            | "forecast-quality"
            | "alert-precision-recall"
            | "canary-evidence"
            | "bounded-staleness"
            | "lead-time-frequency"
            | "change-fail-rate"
            | "failed-deploy-recovery"
            | "ci-wait-time"
            | "broken-main-time"
            | "dead-letter-share"
            | "cache-hit-ratio"
            | "apdex"
            | "error-budget-burn"
            | "availability-mttr"
            | "data-freshness"
            | "training-serving-skew"
            | "calibration-error"
            | "k-anonymity"
            | "worst-slice-gap"
            | "distribution-distance"
            | "population-stability-index"
            | "iso-25012-data-quality"
            | "functional-dependency-g3"
            | "queries-off-schema"
            | "old-release-new-schema"
            | "calls-per-item"
            | "pages-per-row"
            | "business-rule-under-parallel"
            | "isolation-anomalies"
            | "fan-out-tail"
            | "broken-traces"
            | "goodput-under-overload"
            | "dependency-fault-coverage"
            | "optional-became-critical"
            | "cross-service-rule"
            | "operation-coverage"
            | "answers-off-contract"
            | "wrong-success-answers"
            | "undeclared-service-links"
    )
}
