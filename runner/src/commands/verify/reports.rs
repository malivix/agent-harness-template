//! The report files of a run, as they were before a program of this run could write them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::per_unit::Invocation;
use crate::adapters::base_of;
use crate::config::gates::{Action, Step};
use crate::parsers::{OldReport, own_report};

/// What stood at the path of each report before the run, or before the last program that had to
/// write it.
#[derive(Debug, Default)]
pub struct Reports {
    seen: Mutex<BTreeMap<PathBuf, Option<OldReport>>>,
}

impl Reports {
    /// Looks at the reports that the steps of a plan hand to an adapter. Call it before the first
    /// step starts.
    pub(super) fn before_run(root: &Path, steps: &[Invocation<'_>]) -> Self {
        let steps = steps.iter().map(|own| &own.planned.step);
        Self::looking_at(steps.flat_map(|step| handed_on(root, step)))
    }

    fn looking_at(paths: impl Iterator<Item = PathBuf>) -> Self {
        let seen = paths.map(|path| {
            let now = OldReport::seen(&path);
            (path, now)
        });
        Self {
            seen: Mutex::new(seen.collect()),
        }
    }

    /// The report that `step` has to write, as it is before its program starts. From now on it is
    /// old for the later steps too, also when an earlier step of this run wrote it.
    pub(super) fn before_start(&self, root: &Path, step: &Step) -> Option<OldReport> {
        let report = own_report(&step.id, &step.parse)?;
        let old = OldReport::before_start(root, report);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.insert(plain(&root.join(report)), old.clone());
        old
    }

    /// True when a file is at `path` and no program of this run wrote it.
    pub(super) fn is_old(&self, path: &Path) -> bool {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        match seen.get(&plain(path)) {
            Some(Some(old)) => old.is_still_at(path),
            Some(None) => false,
            // Nobody looked before the run, so nobody can say that it is new.
            None => path.exists(),
        }
    }
}

/// The files that a step shares with other steps.
#[derive(Debug, Default)]
pub(super) struct Shared {
    writes: Vec<PathBuf>,
    reads: Vec<PathBuf>,
}

impl Shared {
    pub(super) fn of(root: &Path, step: &Step) -> Self {
        if matches!(step.action, Action::Check(_)) {
            return Self::default();
        }
        let own = own_report(&step.id, &step.parse);
        Self {
            writes: own.map(|own| plain(&root.join(own))).into_iter().collect(),
            reads: handed_on(root, step).collect(),
        }
    }

    /// True when one of the two writes a report that the other one reads.
    pub(super) fn meets(&self, other: &Self) -> bool {
        let uses =
            |one: &Self, path: &PathBuf| one.writes.contains(path) || one.reads.contains(path);
        self.writes.iter().any(|path| uses(other, path))
            || other.writes.iter().any(|path| uses(self, path))
    }
}

/// The reports that `step` hands to its adapter, with those of the merge base.
fn handed_on(root: &Path, step: &Step) -> impl Iterator<Item = PathBuf> {
    let folder = step
        .dir
        .as_ref()
        .map_or(root.to_path_buf(), |dir| root.join(dir));
    step.parse.reports.iter().flat_map(move |path| {
        let path = folder.join(path);
        [plain(&base_of(&path)), plain(&path)]
    })
}

/// `path` without `.` and double slashes, so that two spellings are one file.
fn plain(path: &Path) -> PathBuf {
    path.components().collect()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::config::gates::GatesFile;
    use crate::fixture::Fixture;

    fn steps(tables: &str) -> Vec<Step> {
        let head = "version = 1\n[repo]\ndefault_branch = \"main\"\n";
        GatesFile::from_toml(&format!("{head}{tables}"))
            .unwrap()
            .fast
    }

    fn writes(id: &str, report: &str) -> String {
        format!(
            "[[fast]]\nid = \"{id}\"\nprogram = \"sh\"\nparser = \"sarif\"\nmeasure = \"QM-01\"\n\
             timeout_s = 5\nreport = \"{report}\"\n"
        )
    }

    /// A clock that runs behind or ahead changes nothing.
    #[test]
    fn a_report_from_before_the_run_is_old_whatever_its_time_says() {
        let fixture = Fixture::new("reports_before_run");
        let path = fixture.root().join("lint.sarif");
        let none = Reports::looking_at([path.clone()].into_iter());
        fixture.write("lint.sarif", "one");
        assert!(!none.is_old(&path), "the run wrote it");
        assert!(Reports::default().is_old(&path), "nobody looked");
        let soon = SystemTime::now() + Duration::from_hours(1);
        let file = std::fs::File::open(&path).unwrap();
        file.set_modified(soon).unwrap();
        let reports = Reports::looking_at([path.clone()].into_iter());
        assert!(reports.is_old(&path));
        fixture.write("lint.sarif", "three");
        assert!(!reports.is_old(&path));
        std::fs::remove_file(&path).unwrap();
        assert!(
            !reports.is_old(&path),
            "the adapter says that it is missing"
        );
    }

    #[test]
    fn a_step_that_starts_makes_its_report_old() {
        let fixture = Fixture::new("reports_two_steps");
        let path = fixture.root().join("lint.sarif");
        let all = steps(&writes("lint", "./lint.sarif"));
        let reports = Reports::looking_at([path.clone()].into_iter());
        assert_eq!(reports.before_start(fixture.root(), &all[0]), None);
        fixture.write("lint.sarif", "one");
        assert!(!reports.is_old(&path));
        assert!(reports.before_start(fixture.root(), &all[0]).is_some());
        assert!(reports.is_old(&path));
        fixture.write("lint.sarif", "one");
        assert!(!reports.is_old(&path));
    }

    #[test]
    fn steps_meet_at_a_report_that_one_of_them_writes() {
        let reads = "[[fast]]\nid = \"facts\"\nprogram = \"harness\"\n\
                     args = [\"adapter\", \"tool_reports\"]\nparser = \"facts\"\n\
                     measure = \"QM-01\"\ntimeout_s = 5\ndir = \"app\"\n\
                     reports = [\"out/lint.sarif\"]\n";
        let tables = [
            writes("one", "app/out/lint.sarif"),
            writes("two", "app/./out/lint.sarif"),
            writes("base", "app/out/lint.base.sarif"),
            writes("other", "out/lint.sarif"),
            reads.to_owned(),
        ];
        let all = steps(&tables.concat());
        let [one, two, base, other, facts] = [0, 1, 2, 3, 4].map(|at| {
            let step: &Step = &all[at];
            Shared::of(Path::new("root"), step)
        });
        for (first, second, is_shared) in [
            (&one, &two, true),
            (&one, &facts, true),
            (&facts, &base, true),
            (&one, &base, false),
            (&other, &facts, false),
            (&facts, &facts, false),
        ] {
            assert_eq!(first.meets(second), is_shared, "{first:?} {second:?}");
        }
    }
}
