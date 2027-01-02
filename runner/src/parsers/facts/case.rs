//! The `Case` type.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

use crate::adapters::{Evidence, EvidenceFact, Request};
use crate::checks::change_view::fixes_of;
use crate::config::declared::Declared;
use crate::engine::answer::{Claim, Finding, Gap, LineRange, Origin, Outcome, Reason};
use crate::engine::facts::{
    ByteOrigin, Change, ChangeStatus, ChangedFile, FileLook, ObjectId, SideSet, SourceFile,
    SourceLanguage, SourceSet,
};
use crate::engine::{ByteSource, CommitFacts, CommitKind, History, Limits, ReadPlan, Work, read};
use crate::exit::HarnessError;
use crate::formats::{project_settings, read_side};
use crate::git::Commit;
use crate::measures::architecture;
use crate::measures::run::run_units;
use crate::measures::{Crossing, Judged, PastRuns, Row, Runs, StepWay, Unit, ViewParts};
use crate::mutants::{Mutant, MutantReport, ReportScope};
use crate::record::StepRecord;
use crate::scaffold::lock;

use super::{Beside, CaseCommit, CaseRun, Expected, case_commit};

/// A small made project: files in memory, now and at the merge base. The planted faults are
/// written as such cases, and with no file at all it is what an answer of an adapter is judged
/// beside.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// The files now, by path.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// The files that stand now and at the merge base, unless `files` or `base` has another text
    /// for them. [`RowCases::read`](super::RowCases::read) moves them there.
    #[serde(default)]
    pub both: BTreeMap<String, String>,
    /// The files at the merge base. Without it, and without `both`, there is no merge base.
    pub base: Option<BTreeMap<String, String>>,
    /// For a row that an adapter answers: what it is asked beside the reports, such as
    /// `property:round-trip`.
    #[serde(default)]
    pub items: Vec<String>,
    /// What the row must say, one line for each entry: `path:line name = value`, without the parts
    /// that it does not have.
    #[serde(default)]
    pub found: Vec<String>,
    /// What the row must say that it could not judge, each as `path = reason`. A row whose claim is
    /// an absence proves itself with that: what it must catch is a doubt and no finding.
    #[serde(default)]
    pub open: Vec<String>,
    /// The messages of the commits of the change, newest first.
    #[serde(default)]
    pub commits: Vec<String>,
    /// Patches of past commits in order, as path, removed text and added text per hunk.
    #[serde(default)]
    pub patches: Vec<crate::engine::Patch>,
    /// The commits before the change, oldest first. The last one is the merge base.
    #[serde(default)]
    pub past: Vec<CaseCommit>,
    /// The commits of the change with their files, oldest first.
    #[serde(default)]
    pub own: Vec<CaseCommit>,
    /// The steps that the run had.
    #[serde(default)]
    pub steps: Vec<StepRecord>,
    /// The runs before, oldest first.
    #[serde(default)]
    pub runs: Vec<CaseRun>,
    /// Review decisions about a check and a tree.
    #[serde(default)]
    pub judgments: Vec<crate::ledger::verdicts::CheckJudgment>,
    /// Explicit work records and synthetic task for this reading.
    pub work: Option<crate::ledger::work::Report>,
    /// Synthetic task text.
    pub task: Option<String>,
    /// Reused passes and fresh controls.
    #[serde(default)]
    pub probes: Vec<crate::ledger::CacheProbe>,
    /// Completed tests of one tree and one step.
    #[serde(default)]
    pub receipts: Vec<crate::ledger::TestReceipt>,
    /// Lines of the ledger that do not parse.
    #[serde(default)]
    pub damaged: usize,
    /// The Git tree of each state that somebody can hand over, `HEAD` first.
    #[serde(default)]
    pub states: Vec<(String, String)>,
    /// The Git trees that somebody else reviewed, with the session of the reviewer.
    #[serde(default)]
    pub reviews: Vec<(String, Option<String>)>,
    /// How the steps of the plan run beside each other.
    #[serde(default)]
    pub ways: BTreeMap<String, StepWay>,
    /// The tests with random values: the name, how many values and how many of them failed.
    /// With 0 the report does not say how many.
    #[serde(default)]
    pub trials: Vec<(String, u32, u32)>,
    /// What tests said to changes of the code.
    #[serde(default)]
    pub mutants: Vec<Mutant>,
    /// Full report for cases that need the checked tree and test counts.
    pub mutation_report: Option<MutantReport>,
    /// The confirmed clean tree for a decision comparison, if known.
    pub clean_tree: Option<String>,
    /// The files that `harness sync` writes stand there too. One that it writes whole keeps the text
    /// of the case.
    #[serde(default)]
    pub is_synced: bool,
    /// The row must have no answer here. For a look-alike whose point is that nobody can know.
    #[serde(default)]
    pub is_unknown: bool,
}

impl Case {
    /// Runs `unit` on the case for `row` alone and judges what it says, as a run does it for a
    /// project.
    ///
    /// # Errors
    ///
    /// When the files of the case cannot be read at all.
    pub fn judge(&self, row: &Row, unit: &dyn Unit, beside: Beside<'_>) -> Result<Judged, Reason> {
        let limits = Limits {
            // A case is small, and a test can count its work only on its own thread.
            threads: 0,
            ..Limits::gate()
        };
        let set = Arc::new(self.sources(beside.disk));
        let bytes = Memory(self);
        // A summary needs the same original readings as the scheduled profile.
        let mut rows = vec![row];
        let mut units = vec![unit];
        if row.id == architecture::ROW {
            architecture::add_sources(&mut rows, &mut units)?;
        }
        if matches!(row.id.0, "seen-red" | "copied-oracle") {
            units.push(crate::measures::test_reader());
        }
        let needs = rows
            .iter()
            .fold(row.facts, |all, source| all.with(source.facts));
        let work = || Work::new(CASE_STEPS, None, needs);
        let formats = read_side(&set, SideSet::HEAD, &bytes, &work(), 1);
        let base_formats = [read_side(&set, SideSet::base(0), &bytes, &work(), 1)];
        let settings = vec![
            project_settings(&formats, &set, SideSet::HEAD),
            project_settings(&base_formats[0], &set, SideSet::base(0)),
        ];
        let plan = ReadPlan {
            units: &units,
            needs,
            settings,
        };
        let reading = read(&set, &bytes, plan, &limits)?;
        let base_declared = self.base.as_ref().and_then(declared);
        let head = declared(&self.files);
        let local = head.is_some() || base_declared.is_some();
        let base_declared = base_declared.transpose().map(|d| [d.unwrap_or_default()]);
        // A case with its own declarations follows the same precedence as
        // a checkout, including when the change removes the entire file.
        let declared = local.then(|| {
            let head = head.transpose()?.unwrap_or_default();
            let bases = base_declared.as_ref().map_err(|why| *why)?;
            Ok(head.beside(bases))
        });
        let history = self.history();
        let year = self.year();
        let fixes = fixes_of(&case_commit::messages(&self.own, OWN), self.texts());
        let runs = Runs {
            steps: self.steps.clone(),
            past: Ok(self.past()),
        };
        let evidence: Vec<Evidence> = beside.evidence.into_iter().cloned().collect();
        let catalog = if row.id.0 == "iso-25010-cover" {
            self.project_catalog()
        } else {
            Err(Reason::UndeclaredFact)
        };
        let task = self.fixture_task();
        let parts = ViewParts {
            catalog: catalog.as_ref().map_err(|why| *why),
            reading: &reading,
            bytes: &bytes,
            history: Ok(&history),
            year: Ok(&year),
            patches: Some(&self.patches),
            fixes: self.with_base(&fixes),
            formats: Ok(&formats),
            base_formats: self.with_base(&base_formats[..]),
            declared: match &declared {
                Some(own) => own.as_ref().map_err(|reason| *reason),
                None => beside.declared,
            },
            base_declared: match &base_declared {
                Ok(own) => self.with_base(&own[..]),
                Err(reason) => Err(*reason),
            },
            evidence: &evidence,
            runs: Ok(&runs),
            marks: Err(Reason::NotBuilt),
            task: task.as_ref().ok_or(Reason::NoTaskText),
            fixtures: beside.fixtures,
        };
        let judged = run_units(&units, &parts, &rows, &limits)?;
        judged.into_iter().next().ok_or(Reason::NotReported)
    }

    // Match the checkout: validate the head, apply the merge base.
    fn project_catalog(&self) -> Result<crate::measures::Catalog, Reason> {
        use crate::config::measures::{MeasureSettings, parse};
        let catalog = crate::measures::Catalog::load().map_err(|_fault| Reason::UnknownForm)?;
        let file = "harness/measures.toml";
        let settings = |text: Option<&String>| {
            parse(text.map_or("", String::as_str), Path::new(file), &catalog)
                .map_err(|_fault| Reason::UnknownForm)
        };
        settings(self.files.get(file))?;
        let rows = settings(self.base.as_ref().and_then(|b| b.get(file)))?;
        Ok(catalog.of_project(&MeasureSettings { rows }, &[]))
    }

    /// The first name of a file, on any side, that does not stay in the folder of the case.
    pub(super) fn outside(&self) -> Option<&str> {
        let base = self.base.iter().flat_map(BTreeMap::keys);
        let names = self.files.keys().chain(self.both.keys()).chain(base);
        let mut names = names.map(String::as_str);
        names.find(|name| !lock::is_inside(name))
    }

    /// Writes the files below `folder`.
    ///
    /// # Errors
    ///
    /// When one cannot be written. When the name of one, or a link in `folder`, leads out of it:
    /// for a bad name on any side nothing is written at all.
    pub fn write(&self, folder: &Path) -> Result<(), HarnessError> {
        if let Some(name) = self.outside() {
            // It says what is wrong with the name.
            lock::checked_path(folder, name)?;
        }
        let failed = |error: std::io::Error| HarnessError::Environment {
            what: format!("cannot write a made case: {error}"),
            install: "check the free space of the disk".to_owned(),
        };
        std::fs::create_dir_all(folder).map_err(failed)?;
        for (name, text) in &self.files {
            let path = lock::checked_file(folder, name)?;
            let above = path.parent();
            above
                .map_or(Ok(()), std::fs::create_dir_all)
                .map_err(failed)?;
            std::fs::write(path, text).map_err(failed)?;
        }
        Ok(())
    }

    /// What differs from what the case expects, or `None`. The row must say exactly what is
    /// written in the case, and it must speak about a fault and be silent on the rest.
    #[must_use]
    pub fn fault_of(&self, judged: &Judged, claim: Claim, wanted: Expected) -> Option<String> {
        let is_fault = wanted == Expected::Alarm;
        let said = said(judged);
        let mut expected = self.found.clone();
        expected.sort_unstable();
        let is_open = matches!(judged.outcome, Outcome::Unknown { .. });
        if is_fault && claim == Claim::Absence && !self.open.is_empty() {
            let mut doubts = self.open.clone();
            doubts.sort_unstable();
            let got = open(&judged.outcome);
            (got != doubts).then(|| format!("expected the doubts {doubts:?} and got {got:?}"))
        } else if is_fault && expected.is_empty() {
            Some("the case expects nothing, so it proves nothing".to_owned())
        } else if is_fault && self.is_unknown {
            Some("a fault must be found and not be unknown".to_owned())
        } else if self.is_unknown {
            (!is_open).then(|| format!("it must be unknown and is {}", words(&judged.outcome)))
        } else if is_open || matches!(judged.outcome, Outcome::NotHere) {
            Some(format!("nothing was looked at: {}", words(&judged.outcome)))
        } else if said != expected {
            Some(format!("expected {expected:?} and got {said:?}"))
        } else if is_fault == (is_seen(judged, claim) || is_without_mark(judged)) {
            None
        } else if is_fault {
            Some("the finding is not beyond the limit".to_owned())
        } else if is_without_mark(judged) && !expected.is_empty() {
            // Such a row shows a value and never an alarm. The right value is all it can prove.
            None
        } else {
            Some(format!("it was reported: {said:?}"))
        }
    }

    fn fixture_task(&self) -> Option<crate::ledger::task::Task> {
        self.task.as_ref().map(|text| crate::ledger::task::Task {
            text: text.clone(),
            source: "fixture".to_owned(),
        })
    }

    fn past(&self) -> PastRuns {
        let fact = |(name, tries, failed): &(String, u32, u32)| EvidenceFact {
            row: String::new(),
            item: name.clone(),
            path: None,
            line: None,
            value: f64::from(*failed),
            base: None,
            unit: None,
            tries: Some(*tries).filter(|tries| *tries > 0),
            name: Some(name.clone()),
            text: None,
        };
        let evidence = Evidence {
            facts: self.trials.iter().map(fact).collect(),
            ..Evidence::begin(&Request::default(), "", "")
        };
        let mut mutants = MutantReport::new(String::new(), ReportScope::Change);
        mutants.mutants.clone_from(&self.mutants);
        let (values, runs) = self
            .runs
            .iter()
            .flat_map(CaseRun::entries)
            .partition(|entry| entry.kind == "value");
        PastRuns {
            runs,
            judgments: Ok(self.judgments.clone()),
            work_report: self.work.clone().ok_or(Reason::NotRecorded),
            probes: Ok(self.probes.clone()),
            receipts: Ok(self.receipts.clone()),
            claim_bases: self.with_base(
                self.states
                    .iter()
                    .filter(|(key, _)| key == "base")
                    .map(|(_, tree)| tree.clone())
                    .collect(),
            ),
            values: Ok(values),
            damaged: self.damaged,
            states: self.states.clone(),
            reviews: self.reviews.clone(),
            steps: self.ways.clone(),
            evidence: vec![evidence],
            mutants_clean: self
                .mutation_report
                .as_ref()
                .is_some_and(|report| self.clean_tree.as_ref() == Some(&report.tree)),
            mutants: if let Some(report) = &self.mutation_report {
                Ok(report.clone())
            } else if self.mutants.is_empty() {
                Err(Reason::ToolAbsent)
            } else {
                Ok(mutants)
            },
        }
    }

    fn messages(&self) -> Vec<Commit> {
        let commit = |(at, message): (usize, &String)| Commit {
            sha: format!("{at:040x}"),
            parents: vec![String::new()],
            message: message.clone(),
            files: Vec::new(),
            updated: None,
        };
        let own = case_commit::messages(&self.own, OWN).into_iter().rev();
        own.chain(self.commits.iter().enumerate().map(commit))
            .collect()
    }

    /// The commits of 12 months, newest first.
    fn year(&self) -> History {
        // A path first seen before the merge base is not added again by the change.
        let mut seen = BTreeSet::new();
        let past = case_commit::facts(&self.past, 0, &mut seen);
        let mut commits = case_commit::facts(&self.own, OWN, &mut seen);
        commits.extend(past);
        History {
            commits,
            reaches_back_to: 0,
            complete: true,
            origin: Origin::Fresh,
        }
    }

    /// The path of each changed file with its text before and now.
    fn texts(&self) -> Vec<(PathBuf, String, String)> {
        let nothing = BTreeMap::new();
        let base = self.base.as_ref().unwrap_or(&nothing);
        let paths: BTreeSet<&String> = self.files.keys().chain(base.keys()).collect();
        let texts = paths.into_iter().map(|path| {
            let text = |side: &BTreeMap<String, String>| side.get(path).cloned();
            let (old, new) = (text(base), text(&self.files));
            (
                path.into(),
                old.unwrap_or_default(),
                new.unwrap_or_default(),
            )
        });
        texts.filter(|(_, old, new)| old != new).collect()
    }

    fn history(&self) -> History {
        let facts = |commit: Commit| {
            Some(CommitFacts {
                id: ObjectId::parse(&commit.sha)?,
                parents: Vec::new(),
                time: 0,
                author: [0; 8],
                kind: CommitKind::Other,
                reverts: None,
                files: Vec::new(),
            })
        };
        History {
            commits: self.messages().into_iter().filter_map(facts).collect(),
            reaches_back_to: 0,
            complete: true,
            origin: Origin::Fresh,
        }
    }

    fn with_base<T>(&self, base: T) -> Result<T, Reason> {
        match self.base {
            Some(_) => Ok(base),
            None => Err(Reason::NoMergeBase),
        }
    }

    fn sources(&self, disk: Option<(&Path, Option<&str>)>) -> SourceSet {
        let nothing = BTreeMap::new();
        let base = self.base.as_ref().unwrap_or(&nothing);
        let mut files = Vec::new();
        let mut changed = Vec::new();
        let paths: BTreeSet<&String> = self.files.keys().chain(base.keys()).collect();
        // As Git does it: a new file with the text of one that is gone is that file.
        let moved = |path: &String| {
            let text = self.files.get(path).filter(|_| !base.contains_key(path))?;
            let mut gone = base
                .iter()
                .filter(|(old, _)| !self.files.contains_key(*old));
            Some(gone.find(|(_, old)| *old == text)?.0)
        };
        let moves: BTreeMap<&String, &String> = self
            .files
            .keys()
            .filter_map(|path| Some((path, moved(path)?)))
            .collect();
        for path in paths {
            let (now, before) = (self.files.get(path), base.get(path));
            let shared: Arc<Path> = Arc::from(Path::new(path));
            let both = SideSet::HEAD.with(SideSet::base(0));
            let file = |side, text: &String| SourceFile {
                path: Arc::clone(&shared),
                language: SourceLanguage::of(&shared),
                class: crate::engine::class_of_path(&shared),
                new_class: None,
                hidden: false,
                side,
                origin: ByteOrigin::Disk,
                size: text.len() as u64,
                look: FileLook::Unknown,
            };
            if now == before {
                files.extend(now.map(|text| file(both, text)));
                continue;
            }
            files.extend(now.map(|text| file(SideSet::HEAD, text)));
            files.extend(before.map(|text| file(SideSet::base(0), text)));
            if moves.values().any(|old| *old == path) {
                continue;
            }
            let old = moves.get(path).copied();
            let before = old.map_or(before, |old| base.get(old));
            let status = match (now, before) {
                _ if old.is_some() => ChangeStatus::Renamed,
                (_, None) => ChangeStatus::Added,
                (None, _) => ChangeStatus::Deleted,
                _ => ChangeStatus::Modified,
            };
            changed.push(ChangedFile {
                path: shared,
                old_path: old.map(|old| Arc::from(Path::new(old))),
                status,
                added: other_lines(now, before),
                removed: other_lines(before, now),
            });
        }
        let base_id = disk.and_then(|(_, commit)| commit);
        let base_id = base_id.map_or_else(|| "0".repeat(40), str::to_owned);
        SourceSet {
            root: disk.map_or_else(PathBuf::new, |(root, _)| root.to_path_buf()),
            files,
            gaps: Vec::new(),
            modules: Vec::new(),
            change: Change {
                head: None,
                bases: self.with_base(vec![base_id]),
                files: changed,
                commits: self.messages(),
            },
        }
    }
}

/// True when the row reports something. A finding counts too when nobody can tell whether it is
/// new. A value that cannot be compared shows nothing.
#[must_use]
pub fn is_seen(judged: &Judged, claim: Claim) -> bool {
    judged.crossings.iter().any(|crossing| match crossing {
        Crossing::Beyond | Crossing::ByUnit => true,
        Crossing::NotComparable | Crossing::NoMark | Crossing::TooFew => claim != Claim::Value,
        Crossing::Within => false,
    })
}

fn is_without_mark(judged: &Judged) -> bool {
    // A companion value without a limit proves nothing about a graded count.
    !judged.crossings.is_empty() && judged.crossings.iter().all(|c| *c == Crossing::NoMark)
}

/// Each entry as a case writes it, sorted.
fn said(judged: &Judged) -> Vec<String> {
    let Outcome::Found { rows, .. } = &judged.outcome else {
        return Vec::new();
    };
    let mut said: Vec<String> = rows.iter().map(|(finding, _)| line_of(finding)).collect();
    said.sort_unstable();
    said
}

/// What the row could not judge, as a case writes it, sorted. Empty when it has an answer.
fn open(outcome: &Outcome) -> Vec<String> {
    let Outcome::Unknown { open, .. } = outcome else {
        return Vec::new();
    };
    let line = |gap: &Gap| format!("{} = {}", gap.path.display(), gap.reason.text());
    let mut lines: Vec<String> = open.iter().map(line).collect();
    lines.sort_unstable();
    lines
}

fn line_of(finding: &Finding) -> String {
    let place = &finding.place;
    let mut line = String::new();
    if let Some(path) = &place.path {
        line.push_str(&path.to_string_lossy());
    }
    if let Some(lines) = place.lines {
        line.push(':');
        line.push_str(&lines.first.to_string());
    }
    if let Some(name) = &place.name {
        line.push(' ');
        line.push_str(name);
    }
    line.push_str(" = ");
    line.push_str(&finding.sides.head.to_string());
    line.trim_start().to_owned()
}

fn words(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Found { .. } => "found".to_owned(),
        Outcome::Clear { .. } => "clear".to_owned(),
        Outcome::NoneNew { .. } => "none new".to_owned(),
        Outcome::Unchanged { .. } => "unchanged".to_owned(),
        Outcome::Unknown { why, .. } => {
            let why: Vec<&str> = why.iter().map(|reason| reason.text()).collect();
            format!("unknown ({})", why.join(", "))
        }
        Outcome::NotHere => "not here".to_owned(),
    }
}

/// The ID of the newest commit of the change, far from those before it.
const OWN: usize = 1 << 20;

/// Enough for a file of a few hundred lines, and few enough that a unit that never ends stops.
const CASE_STEPS: u64 = 10_000_000;

/// Match each occurrence once. A repeated action can itself be the change.
/// Synthetic cases approximate the diff without reconstructing moves.
fn other_lines(text: Option<&String>, other: Option<&String>) -> Vec<LineRange> {
    let mut known = std::collections::HashMap::<_, usize>::new();
    for line in other.into_iter().flat_map(|own| own.lines()) {
        *known.entry(line).or_default() += 1;
    }
    let lines = (1..).zip(text.into_iter().flat_map(|own| own.lines()));
    let mut changed = Vec::<LineRange>::new();
    for (number, line) in lines {
        if let Some(left) = known.get_mut(line)
            && *left > 0
        {
            *left -= 1;
        } else if let Some(last) = changed.last_mut()
            && last.last + 1 == number
        {
            last.last = number;
        } else {
            changed.push(LineRange::one(number));
        }
    }
    changed
}

fn declared(files: &BTreeMap<String, String>) -> Option<Result<Declared, Reason>> {
    let text = files.get("harness/declared.toml")?;
    Some(toml::from_str(text).map_err(|_error| Reason::UnknownForm))
}

/// The files of a case as the engine asks for them.
#[derive(Debug)]
struct Memory<'a>(&'a Case);

impl ByteSource for Memory<'_> {
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        let path = file.path.to_str().ok_or(Reason::Unreadable)?;
        let side = if file.side.has(SideSet::HEAD) {
            Some(&self.0.files)
        } else {
            self.0.base.as_ref()
        };
        let text = side.and_then(|files| files.get(path));
        into.clear();
        into.extend_from_slice(text.ok_or(Reason::Unreadable)?.as_bytes());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{LineRange, other_lines};

    #[test]
    fn one_original_occurrence_cannot_hide_a_repeated_line() {
        let before = String::from("a\nb\nc\n");
        let after = String::from("a\nb\nb\nextra\nc\nfinal\n");
        assert_eq!(
            other_lines(Some(&after), Some(&before)),
            [LineRange { first: 3, last: 4 }, LineRange::one(6)]
        );
        assert_eq!(
            other_lines(Some(&before), Some(&after)),
            Vec::<LineRange>::new()
        );
    }
}
