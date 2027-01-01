//! The runner of the units, with small units of its own.

use super::*;
use crate::checks::{ReadingCell, SharedReading};
use crate::engine::answer::{Finding, Gap, Newness, Place};
use crate::engine::facts::SideSet;
use crate::fixture::Fixture;
use crate::measures::{Catalog, Scope, UnitName};

/// Rows of the units `graph`, `size` and `copies`, which these units stand for.
const CYCLE: &str = "new-dependency-cycle";
const LENGTH: &str = "function-length";
const PLANNED: &str = "unimplemented-example";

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
        catalog: Err(none),
        history: Err(none),
        patches: None,
        year: Err(none),
        fixes: Err(none),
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
    // Keep an unimplemented sibling even after all graph rows ship.
    let mut planned = catalog.find("ways-to-do-one-job").unwrap().clone();
    planned.id = MeasureId(PLANNED);
    let rows = [&planned, catalog.find(CYCLE).unwrap()];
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

/// Makes `name` a repository of its own that Git lists as one entry, with a new commit in it.
fn add_module(fixture: &Fixture, name: &str) {
    let inner = Fixture::new("measures_run_module_seed");
    inner.git_init();
    inner.write("b.py", "B = 1\n");
    inner.commit("feat: start the module");
    std::fs::rename(inner.root(), fixture.root().join(name)).unwrap();
    fixture.git(&["-c", "advice.addEmbeddedRepo=false", "add", name]);
}

/// Its files belong to somebody else. It hides nothing while it stands at the same commit.
#[test]
fn a_submodule_that_the_change_left_alone_hides_nothing_new() {
    let fixture = repository("module", 0);
    add_module(&fixture, "vend");
    fixture.commit("feat: add a submodule");
    fixture.git(&["branch", "-f", "main"]);
    fixture.write("new.py", "B = 3\n");
    let catalog = Catalog::load().unwrap();
    let judged = |row| {
        let row = catalog.find(row).unwrap();
        let cell = cell(&fixture);
        let shared = cell.for_rows(&[row]).unwrap();
        let project = crate::formats::Formats::default();
        let bases = [crate::formats::Formats::default()];
        let parts = ViewParts {
            formats: Ok(&project),
            base_formats: Ok(&bases),
            ..parts(shared)
        };
        let judged = run(&parts, &[row], &Limits::gate());
        judged.unwrap().pop().unwrap().outcome
    };
    // Rows on the change, and those on the whole project that weigh their doubts.
    let (of_change, weighs) = ("swallowed-errors", CYCLE);
    assert!(matches!(
        judged(of_change),
        Outcome::NotHere | Outcome::Clear { .. }
    ));
    let Outcome::NoneNew { open, .. } = judged(weighs) else {
        panic!("{:?}", judged(weighs));
    };
    assert_eq!(
        open,
        [Gap::file(&Path::new("vend").into(), Reason::PartUnread)]
    );
    // Without a word of its own a row on the project cannot know what is in there.
    let plain = of_project(&fixture, "tests-in-quarantine");
    assert!(matches!(plain, Outcome::Unknown { .. }), "{plain:?}");

    // It may use the package that nothing here uses, so that is no finding.
    fixture.write("package.json", r#"{"dependencies": {"left-pad": "1"}}"#);
    let packages = catalog.find("unused-dependencies").unwrap();
    let unread = cell(&fixture);
    let shared = unread.for_rows(&[packages]).unwrap();
    let work = crate::engine::Work::new(u64::MAX, None, packages.facts);
    let set = &shared.reading.sources;
    let read = |side| crate::formats::read_side(set, side, &shared.bytes, &work, 1);
    let (project, base) = (read(SideSet::HEAD), [read(SideSet::base(0))]);
    let parts = ViewParts {
        formats: Ok(&project),
        base_formats: Ok(&base),
        ..parts(shared)
    };
    let unused = run(&parts, &[packages], &Limits::gate()).unwrap().pop();
    let unused = unused.unwrap().outcome;
    assert!(matches!(unused, Outcome::Unknown { .. }), "{unused:?}");

    // Each change of the module can bring anything.
    fixture.write("vend/b.py", "B = 2\n");
    for row in [of_change, weighs] {
        assert!(matches!(judged(row), Outcome::Unknown { .. }), "{row}");
    }
}

/// Pip follows a link in the project, and what it leads to can name other packages.
#[cfg(unix)]
#[test]
fn a_list_behind_a_link_is_a_new_doubt_when_it_names_something_else() {
    use std::os::unix::fs::symlink;
    let asked = "-r deps.txt\n";
    for (at, (text, link, target)) in [
        (asked, "deps.txt", "lists/real.txt"),
        ("", "requirements.txt", "lists/real.txt"),
        ("-r linked/real.txt\n", "linked", "lists"),
        (asked, "deps.txt", "deps.txt"),
        (asked, "deps.txt", "/dev/zero"),
    ]
    .into_iter()
    .enumerate()
    {
        let fixture = repository(&format!("linked_list_{at}"), 0);
        if !text.is_empty() {
            fixture.write("requirements.txt", text);
        }
        fixture.write("lists/real.txt", "requests\n");
        fixture.write("use.py", "import requests\n");
        symlink(target, fixture.root().join(link)).unwrap();
        fixture.commit("feat: keep the packages behind a link");
        fixture.git(&["branch", "-f", "main"]);
        let outcome = || {
            let catalog = Catalog::load().unwrap();
            let packages = catalog.find("unused-dependencies").unwrap();
            let unread = cell(&fixture);
            let shared = unread.for_rows(&[packages]).unwrap();
            let work = crate::engine::Work::new(u64::MAX, None, packages.facts);
            let set = &shared.reading.sources;
            let read = |side| crate::formats::read_side(set, side, &shared.bytes, &work, 1);
            let (project, base) = (read(SideSet::HEAD), [read(SideSet::base(0))]);
            let parts = ViewParts {
                formats: Ok(&project),
                base_formats: Ok(&base),
                ..parts(shared)
            };
            let judged = run(&parts, &[packages], &Limits::gate());
            judged.unwrap().pop().unwrap().outcome
        };
        fixture.write("new.py", "B = 3\n");
        let before = outcome();
        assert!(
            matches!(before, Outcome::NoneNew { .. }),
            "{at}: {before:?}"
        );
        fixture.write("lists/real.txt", "flask\n");
        let after = outcome();
        let is_doubt = matches!(after, Outcome::Unknown { .. });
        assert_eq!(is_doubt, at < 3, "{at}: {after:?}");
    }
}

#[test]
fn a_later_interval_limit_preserves_the_finished_pair_count() {
    let fixture = repository("span_limit", 0);
    fixture.write("new.py", "def f(a): return a+a\n");
    let catalog = Catalog::load().unwrap();
    let rows = ["dep-degree", "live-variables-span"].map(|id| catalog.find(id).unwrap());
    let cell = cell(&fixture);
    let shared = cell.for_rows(&rows).unwrap();
    let run_rows = |requested: &[&crate::measures::Row], budget| {
        let view = View::new(
            parts(shared),
            crate::engine::Work::new(budget, None, FactSet::ALL),
        );
        let mut out = Answers::new(requested);
        let result = crate::measures::data_flow::UNIT.run(&view, &mut out);
        (view.work().spent(), out.finish(result, view.work()))
    };
    let (budget, first) = run_rows(&rows[..1], u64::MAX);
    assert_eq!(first[0].answers.values.len(), 1);
    let (_, both) = run_rows(&rows, budget);
    assert_eq!(both[0], first[0]);
    assert!(
        both[1]
            .answers
            .gaps
            .iter()
            .any(|g| g.reason == Reason::WorkLimit)
    );
}

#[test]
fn an_unrelated_open_decision_cannot_erase_a_proven_missing_effect_or_give_a_pass() {
    use crate::engine::answer::{BaseCoverage, Bound, LinkCount, Origin, RowAnswers, SideCoverage};
    let catalog = Catalog::load().unwrap();
    let files: crate::engine::BitSet = [0].into_iter().collect();
    let links = LinkCount {
        certain: 0,
        doubtful: 0,
        missing: 0,
    };
    let head = SideCoverage::new(files.clone(), files, vec![], links);
    let coverage = Coverage::new(head, BaseCoverage::NotNeeded, Origin::Fresh);
    let other = Gap::file(&Arc::from(Path::new("other.py")), Reason::NotReported);
    for id in ["mcdc-unique-cause", "mcdc-masking"] {
        let row = catalog.find(id).unwrap();
        let mut answers = RowAnswers {
            examined: Some(2),
            ..RowAnswers::default()
        };
        let check = |a| judge_items(row, a, vec![other.clone()], &coverage);
        assert!(matches!(check(answers.clone()), Outcome::Unknown { .. }));
        answers
            .findings
            .push(Finding::new(Place::project(), "missing effect"));
        let Outcome::Found {
            rows, open, bound, ..
        } = check(answers.clone())
        else {
            panic!("lost a confirmed missing effect");
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(open, std::slice::from_ref(&other));
        assert_eq!(bound, Bound::AtLeast);
        answers.gaps.push(Gap::whole(Reason::OtherTree));
        assert!(matches!(check(answers), Outcome::Unknown { .. }));
    }
}
