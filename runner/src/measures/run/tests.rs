//! The runner of the units, with small units of its own.

use super::*;
use crate::checks::{ReadingCell, SharedReading};
use crate::engine::answer::{Finding, Newness, Place};
use crate::fixture::Fixture;
use crate::measures::{Catalog, Scope, UnitName};

/// Rows of the units `graph`, `size` and `copies`, which these units stand for.
const CYCLE: &str = "new-dependency-cycle";
const LENGTH: &str = "function-length";
const PLANNED: &str = "ways-to-do-one-job";

fn fail() {
    panic!("a fault of this unit");
}

#[derive(Debug)]
struct Panics;
impl Unit for Panics {
    fn name(&self) -> UnitName {
        UnitName("graph")
    }
    fn run(&self, _view: &View<'_>, _out: &mut Answers<'_>) -> Result<(), Reason> {
        fail();
        Ok(())
    }
}

/// It says that it looked and that there is nothing, whatever was read.
#[derive(Debug)]
struct Says(&'static str, &'static str);
impl Unit for Says {
    fn name(&self) -> UnitName {
        UnitName(self.0)
    }
    fn run(&self, _view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.looked(MeasureId(self.1), 5);
        Ok(())
    }
}

/// Reports one finding in the row of cycles.
#[derive(Debug)]
struct Finds;
impl Unit for Finds {
    fn name(&self) -> UnitName {
        UnitName("graph")
    }
    fn run(&self, _view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        let row = MeasureId(CYCLE);
        out.looked(row, 1);
        out.finding(row, Finding::new(Place::project(), "a cycle"));
        Ok(())
    }
}

/// Only the row of cycles has code. It has no answer when it is asked for another one.
#[derive(Debug)]
struct Part;
impl Unit for Part {
    fn name(&self) -> UnitName {
        UnitName("graph")
    }
    fn builds(&self, row: MeasureId) -> bool {
        row.0 == CYCLE
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        // Only the planned row declares the links.
        if !out.is_due(MeasureId(PLANNED)) && !view.work().has(FactGroup::Links) {
            out.looked(MeasureId(CYCLE), 5);
        }
        Ok(())
    }
}

/// The base has two files, and the change touches `new.py`.
fn repository(name: &str, long: usize) -> Fixture {
    let fixture = Fixture::new(&format!("measures_run_{name}"));
    fixture.git_init();
    fixture.write("old.py", &format!("A = 1\n{}", "#".repeat(long)));
    fixture.write("new.py", "B = 1\n");
    fixture.commit("feat: start");
    fixture.branch("feat");
    fixture.write("new.py", "B = 2\n");
    fixture
}

fn cell(fixture: &Fixture) -> ReadingCell {
    let root = fixture.root().to_path_buf();
    ReadingCell::new(root, Some("main".to_owned()), FactSet::default(), vec![])
}

fn parts(shared: &SharedReading) -> ViewParts<'_> {
    let none = Reason::UndeclaredFact;
    ViewParts {
        reading: &shared.reading,
        bytes: &shared.bytes,
        history: Err(none),
        formats: Err(none),
        base_formats: Err(none),
        declared: Err(none),
        base_declared: Err(none),
        evidence: &[],
        runs: Err(none),
        marks: Err(none),
        task: Err(none),
        fixtures: Err(none),
    }
}

fn whys(judged: &Judged) -> &[Reason] {
    match &judged.outcome {
        Outcome::Unknown { why, .. } => why,
        Outcome::Found { .. }
        | Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::NotHere => &[],
    }
}

#[test]
fn a_unit_that_panics_loses_its_own_rows_only() {
    let fixture = repository("panics", 0);
    let catalog = Catalog::load().unwrap();
    let rows = [CYCLE, LENGTH].map(|id| catalog.find(id).unwrap());
    let cell = cell(&fixture);
    let shared = cell.for_rows(&rows).unwrap();
    let size = Says("size", LENGTH);
    for threads in [0, 1, 8] {
        let limits = Limits {
            threads,
            ..Limits::gate()
        };
        let units: [&dyn Unit; 2] = [&size, &Panics];
        let judged = run_units(&units, &parts(shared), &rows, &limits).unwrap();
        assert_eq!([judged[0].row.0, judged[1].row.0], [CYCLE, LENGTH]);
        assert_eq!(whys(&judged[0]), [Reason::NotReported]);
        // A value row that looked and gave no value.
        assert_eq!(whys(&judged[1]), [Reason::NotReported]);
    }
}

/// Else a planned row could look clear, or pull in facts that nobody uses.
#[test]
fn a_unit_can_hold_rows_with_and_without_code() {
    let fixture = repository("part", 0);
    let catalog = Catalog::load().unwrap();
    let rows = [PLANNED, CYCLE].map(|id| catalog.find(id).unwrap());
    let cell = cell(&fixture);
    let shared = cell.for_rows(&rows[1..]).unwrap();
    let judged = run_units(&[&Part], &parts(shared), &rows, &Limits::gate()).unwrap();
    assert_eq!(whys(&judged[0]), [Reason::NotBuilt]);
    assert!(matches!(judged[1].outcome, Outcome::Clear { .. }));
    assert!(!rows[0].is_built() && rows[1].is_built());
}

#[test]
fn a_file_that_was_not_read_is_in_the_scope_of_the_project_and_not_of_the_change() {
    let fixture = repository("scope", 9 << 20);
    let catalog = Catalog::load().unwrap();
    let find = |scope, claim| {
        let mut rows = catalog.rows().iter();
        let row = rows.find(|row| {
            let plain = !row.facts.has_any(&[FactGroup::Imports, FactGroup::Links]);
            row.text.scope == scope && row.text.claim == claim && plain && !row.text.off
        });
        row.unwrap()
    };
    let cell = cell(&fixture);
    let of = |scope| {
        let row = find(scope, Claim::Presence);
        let base = [catalog.find(CYCLE).unwrap()];
        let shared = cell.for_rows(&base).unwrap();
        let unit = Says(row.unit.0, row.id.0);
        let limits = Limits::gate();
        run_units(&[&unit], &parts(shared), &[row], &limits)
            .unwrap()
            .pop()
            .unwrap()
    };
    let clear = |judged: &Judged| matches!(judged.outcome, Outcome::Clear { examined: 5, .. });
    assert!(clear(&of(Scope::Change)));
    assert_eq!(whys(&of(Scope::Project)), [Reason::TooLarge]);
}

#[test]
fn a_row_of_an_adapter_that_nobody_asked_is_unknown() {
    let fixture = repository("evidence", 0);
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("formatter-differences").unwrap();
    let cell = cell(&fixture);
    let shared = cell.for_rows(&[row]).unwrap();
    let unit = Says(row.unit.0, row.id.0);
    let limits = Limits::gate();
    let judged = run_units(&[&unit], &parts(shared), &[row], &limits).unwrap();
    assert_eq!(whys(&judged[0]), [Reason::ToolAbsent]);
}

#[test]
fn a_finding_gets_its_crossing_and_a_row_without_a_unit_is_an_error() {
    let fixture = repository("crossing", 0);
    let catalog = Catalog::load().unwrap();
    let rows = [catalog.find(CYCLE).unwrap()];
    let cell = cell(&fixture);
    let shared = cell.for_rows(&rows).unwrap();
    let limits = Limits::gate();
    let judged = run_units(&[&Finds], &parts(shared), &rows, &limits).unwrap();
    // The unit did not say what the base had, so nobody can call it new.
    assert_eq!(
        judged[0].crossings,
        [crate::measures::Crossing::NotComparable]
    );
    let lost = run_units(&[], &parts(shared), &rows, &limits);
    assert_eq!(lost, Err(Reason::NotBuilt));
}

#[test]
fn a_built_in_step_leaves_the_rows_of_programs_and_of_the_run_for_later() {
    let catalog = Catalog::load().unwrap();
    let is_due = |id, when| is_due_in_step(catalog.find(id).unwrap(), when);
    assert!(is_due("commit-form", RunWhen::Verify));
    assert!(!is_due("checks-really-ran", RunWhen::Verify));
    assert!(!is_due("formatter-differences", RunWhen::Ci));
    assert!(!is_due("protected-files-changed", RunWhen::Verify));
    assert!(is_due("protected-files-changed", RunWhen::Ci));
}

/// The outcome of a row about the whole project, for a unit that finds nothing.
fn of_project(fixture: &Fixture, row: &str) -> Outcome {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(row).unwrap();
    let cell = cell(fixture);
    let shared = cell.for_rows(&[row]).unwrap();
    let unit = Says(row.unit.0, row.id.0);
    let judged = run_units(&[&unit], &parts(shared), &[row], &Limits::gate());
    judged.unwrap().pop().unwrap().outcome
}

#[test]
fn a_link_that_the_change_left_alone_hides_nothing() {
    let fixture = repository("link", 0);
    let link = |name| std::os::unix::fs::symlink("old.py", fixture.root().join(name)).unwrap();
    link("link.py");
    fixture.commit("feat: add a link");
    fixture.git(&["branch", "-f", "main"]);
    fixture.write("new.py", "B = 3\n");
    let row = "tests-in-quarantine";
    let outcome = of_project(&fixture, row);
    assert!(matches!(outcome, Outcome::Clear { .. }), "{outcome:?}");
    // A new one can stand where a file was.
    std::fs::remove_file(fixture.root().join("new.py")).unwrap();
    link("new.py");
    let changed = of_project(&fixture, row);
    assert!(matches!(changed, Outcome::Unknown { .. }), "{changed:?}");
}

/// The file is written by hand from now on. Only what the change adds is new in it.
#[test]
fn a_file_that_loses_its_generated_mark_is_judged() {
    const OLD: &str = "try:\n    a()\nexcept OSError:\n    pass\n";
    let fixture = repository("mark", 0);
    fixture.write("made.py", &format!("# @generated\n{OLD}"));
    fixture.commit("feat: add what a program wrote");
    fixture.git(&["branch", "-f", "main"]);
    let new = OLD
        .replace("a()", "b()")
        .replace("OSError", "PermissionError");
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("swallowed-errors").unwrap();
    let newness = |text: &str| {
        fixture.write("made.py", text);
        let cell = cell(&fixture);
        let shared = cell.for_rows(&[row]).unwrap();
        let judged = run(&parts(shared), &[row], &Limits::gate());
        let outcome = judged.unwrap().pop().unwrap().outcome;
        let Outcome::Found { rows, .. } = outcome else {
            return Vec::new();
        };
        rows.into_iter().map(|(_, newness)| newness).collect()
    };
    assert_eq!(newness(&format!("# @generated\n{OLD}{new}")), []);
    assert_eq!(newness(OLD), [Newness::Old]);
    let both = newness(&format!("{OLD}{new}"));
    assert_eq!(both, [Newness::Old, Newness::New]);
}

#[test]
fn a_file_in_a_language_that_the_row_does_not_read_is_no_gap() {
    let fixture = repository("language", 0);
    fixture.write("lib.rs", "fn a( {\n");
    let outcome = of_project(&fixture, "tests-in-quarantine");
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
    let other = of_project(&fixture, "invented-packages");
    assert!(matches!(other, Outcome::Clear { .. }), "{other:?}");
}
