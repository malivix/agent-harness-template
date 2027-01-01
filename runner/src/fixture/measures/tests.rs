//! The fixture runner refuses every way to prove nothing.

use std::path::Path;

use super::{Trial, prove, run_fixtures};
use crate::adapters::Room;
use crate::engine::answer::{Finding, LineRange, Outcome, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FactSet, SideSet};
use crate::fixture::{Fixture, FixtureState};
use crate::measures::{
    Answers, Catalog, MeasureId, NotBuiltUnit, Row, RowText, UNITS, Unit, UnitEntry, UnitName, View,
};
use crate::parsers::facts::RowCases;

const ID: MeasureId = MeasureId("made-row");

/// How a made unit behaves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Behaviour {
    /// It reports each file with `fault` in its path.
    Right,
    Silent,
    Always,
    /// It finds everything and says nothing about having looked.
    Mute,
    WrongPlace,
    /// It gives the size of each file as a value.
    Size,
}

#[derive(Debug)]
struct Made(Behaviour);

impl Unit for Made {
    fn name(&self) -> UnitName {
        UnitName("made")
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        let files = view.sources().files.iter();
        for file in files.filter(|file| file.side.has(SideSet::HEAD)) {
            if self.0 != Behaviour::Mute {
                answers.looked(ID, 1);
            }
            let place = Place::lines(&file.path, LineRange::one(1));
            let has_fault = file.path.to_string_lossy().contains("fault");
            match self.0 {
                Behaviour::Right | Behaviour::Mute if has_fault => {
                    answers.finding(ID, Finding::new(place, "made"));
                }
                Behaviour::Always => answers.finding(ID, Finding::new(place, "made")),
                Behaviour::WrongPlace if has_fault => {
                    let other = Place::lines(&file.path, LineRange::one(2));
                    answers.finding(ID, Finding::new(other, "made"));
                }
                Behaviour::Size => {
                    let sides = Sides::head(Value::count(file.size));
                    answers.value(ID, place, sides, Rests::OnPlace);
                }
                Behaviour::Right | Behaviour::Mute | Behaviour::WrongPlace | Behaviour::Silent => {}
            }
        }
        Ok(())
    }
}

fn row(claim: &str, limit: &str) -> Row {
    let text = format!(
        "name = 'n'\narea = 'a'\nclaim = '{claim}'\nscope = 'project'\nlevel = 'medium'\n\
         limit = {limit}\nrun = 'ci'\nlanguages = ['rust', 'go']\nfacts = ['files']\ntrust = 't'\n\
         computes = 'c'\nthreshold = 't'\nunknown_when = 'u'\nfault = 'f'\nlookalike = 'l'\n\
         proof = 'planted'\nlimit_test = 'both'\n"
    );
    let text: RowText = toml::from_str(&text).unwrap();
    Row {
        id: ID,
        unit: UnitName("made"),
        facts: FactSet::of(&text.facts),
        text,
        proof: None,
    }
}

fn run(row: &Row, unit: &dyn Unit, cases: &str) -> [FixtureState; 2] {
    // Tests run at the same time, and each has a folder of its own.
    let thread = std::thread::current();
    let fixture = Fixture::new(&format!(
        "trial_{}",
        thread.name().unwrap().replace("::", "_")
    ));
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let trial = Trial {
        row,
        unit,
        room: &room,
        catalog: &catalog,
    };
    let cases = RowCases::read(cases, Path::new("cases.toml")).unwrap();
    let (value, limit) = prove(&trial, &cases);
    [value, limit]
}

/// Both languages with the same cases: `{}` is replaced by the ending of the files.
fn both(cases: &str) -> String {
    let rust = cases.replace("LANG", "rust").replace("{}", "rs");
    rust + &cases.replace("LANG", "go").replace("{}", "go")
}

const GOOD: &str = "
[LANG.fault]
files = { 'fault.{}' = '' }
found = ['fault.{}:1 = 1']
[LANG.lookalike]
files = { 'good.{}' = '' }
";

fn failure(state: &FixtureState) -> &str {
    match state {
        FixtureState::Failed(text) => text,
        FixtureState::Passed => "PASSED",
        FixtureState::Missing => "MISSING",
        FixtureState::NotNeeded => "NOT NEEDED",
    }
}

#[test]
fn only_a_unit_that_finds_the_fault_and_nothing_else_passes() {
    let row = row("presence", "{ kind = 'fixed' }");
    let value = |behaviour| {
        let [value, _] = run(&row, &Made(behaviour), &both(GOOD));
        failure(&value).to_owned()
    };
    assert_eq!(value(Behaviour::Right), "PASSED");
    assert!(value(Behaviour::Silent).contains("expected"));
    assert!(value(Behaviour::Always).starts_with("rust: the look-alike"));
    assert!(value(Behaviour::Mute).contains("nothing was looked at"));
    assert!(value(Behaviour::WrongPlace).contains("fault.rs:2"));
}

#[test]
fn a_unit_that_is_not_built_does_not_pass() {
    let row = row("presence", "{ kind = 'fixed' }");
    let [value, limit] = run(&row, &NotBuiltUnit(UnitName("made")), &both(GOOD));
    assert!(failure(&value).contains("not built"), "{value:?}");
    assert_eq!(limit, FixtureState::Missing);
}

#[test]
fn a_case_that_proves_nothing_is_refused() {
    let row = row("presence", "{ kind = 'fixed' }");
    let value = |cases: &str| {
        let [value, _] = run(&row, &Made(Behaviour::Right), cases);
        failure(&value).to_owned()
    };
    let without = |line: &str| both(&GOOD.replace(line, ""));
    assert_eq!(value(""), "MISSING");
    let lookalike = "[LANG.lookalike]\nfiles = { 'good.{}' = '' }\n";
    assert_eq!(value(&without(lookalike)), "MISSING");
    assert!(value(&without("found = ['fault.{}:1 = 1']\n")).contains("proves nothing"));
    // A look-alike without a file: silence about nothing.
    assert!(value(&both(&GOOD.replace("'good.{}' = ''", ""))).contains("nothing was looked at"));
    // One of the two languages is missing, or one that the row does not know is there.
    let rust = GOOD.replace("LANG", "rust").replace("{}", "rs");
    assert_eq!(value(&rust), "MISSING");
    let other = both(GOOD) + &GOOD.replace("LANG", "rusty");
    assert!(value(&other).contains("`rusty`"));
}

#[test]
fn a_limit_must_be_crossed_and_just_missed() {
    let row = row("value", "{ kind = 'fixed', over = 5 }");
    let limit = |beyond: usize, within: usize| {
        let case = |name: &str, size: usize| {
            // A comment, so that the file is code.
            let text = format!("{:x<size$}", if size > 1 { "//" } else { " " });
            format!(
                "[LANG.{name}]\nfiles = {{ 'a.{{}}' = '{text}' }}\nfound = ['a.{{}}:1 = {size}']\n"
            )
        };
        let cases = both(&(case("beyond", beyond) + &case("within", within)));
        let [value, limit] = run(&row, &Made(Behaviour::Size), &cases);
        assert_eq!(value, FixtureState::Missing);
        failure(&limit).to_owned()
    };
    assert_eq!(limit(6, 5), "PASSED");
    assert!(limit(5, 4).contains("not beyond the limit"));
    assert!(limit(7, 6).contains("inside of the limit: it was reported"));
    assert!(limit(60, 5).contains("too far"));
    assert!(limit(6, 1).contains("too far"));
}

#[test]
fn a_limit_without_a_number_needs_cases_that_are_nearly_the_same() {
    let row = row("presence", "{ kind = 'declared' }");
    let limit = |more: usize| {
        let text = "// a\n".repeat(more);
        let cases = format!(
            "[LANG.beyond]\nfiles = {{ 'fault.{{}}' = '// a' }}\nfound = ['fault.{{}}:1 = 1']\n\
             [LANG.within]\nfiles = {{ 'good.{{}}' = \'\'\'\n{text}\'\'\' }}\n"
        );
        let [_, limit] = run(&row, &Made(Behaviour::Right), &both(&cases));
        failure(&limit).to_owned()
    };
    assert_eq!(limit(1), "PASSED");
    assert!(limit(4).contains("too far"));
}

#[test]
fn every_built_row_proves_itself() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/measures");
    let report = run_fixtures(UNITS, &folder).unwrap();
    let catalog = Catalog::load().unwrap();
    let built = catalog.rows().iter().filter(|row| row.is_built()).count();
    assert_eq!(report.rows.len(), built);
    for result in report.rows {
        for state in [&result.value, &result.limit] {
            let is_good = matches!(state, FixtureState::Passed | FixtureState::NotNeeded);
            assert!(is_good, "{}: {state:?}", result.row);
        }
    }
}

#[test]
fn a_missing_folder_is_an_error_and_a_missing_file_is_no_pass() {
    let fixture = Fixture::new("a_missing_folder_is_an_error_and_a_missing_file_is_no_pass");
    let own = ["existing", "fixtures"];
    let is_own = |entry: &&UnitEntry| own.contains(&entry.unit.name().0);
    let units: Vec<_> = UNITS.iter().filter(is_own).copied().collect();
    run_fixtures(&units, &fixture.root().join("none")).unwrap_err();
    let report = run_fixtures(&units, fixture.root()).unwrap();
    assert_ne!(report.rows, []);
    for result in report.rows {
        assert_eq!(result.value, FixtureState::Missing);
        assert_ne!(result.limit, FixtureState::Passed);
    }
}

/// A report that ends too early, or that has a byte that is no text, never passes.
#[test]
fn a_damaged_report_is_never_clear() {
    let fixture = Fixture::new("a_damaged_report_is_never_clear");
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/measures");
    let mut judged = 0;
    for name in ["tool_reports", "test_reports"] {
        let entry = UNITS.iter().find(|entry| entry.unit.name().0 == name);
        let unit = entry.unwrap().unit;
        for row in catalog.of_unit(unit.name()) {
            let trial = Trial {
                row,
                unit,
                room: &room,
                catalog: &catalog,
            };
            let path = folder.join(name).join(row.id.0).join("cases.toml");
            let text = std::fs::read_to_string(&path).unwrap();
            let cases = RowCases::read(&text, &path).unwrap();
            let fault = cases["any"].fault.as_ref().unwrap();
            let mut files = fault.files.iter();
            let report = files.find(|(file, _)| !file.contains(".base.") && !file.contains('/'));
            let (file, whole) = report.unwrap();
            // Every byte took 13 seconds and found nothing more.
            let is_cut = |end: &usize| end.is_multiple_of(13) || whole.as_bytes()[*end] == b'\n';
            for end in (0..whole.trim_end().len()).filter(is_cut) {
                let mut case = fault.clone();
                case.files.insert(file.clone(), whole[..end].to_owned());
                let outcome = trial.judge(&case).unwrap().outcome;
                let is_pass = matches!(outcome, Outcome::Clear { .. } | Outcome::Unchanged { .. });
                assert!(!is_pass, "{} cut at {end}: {outcome:?}", row.id);
                judged += 1;
            }
        }
    }
    assert!(judged > 300, "{judged}");
}

#[test]
fn one_recording_cannot_clear_two_functions_or_a_test_helper() {
    let fixture = Fixture::new("one_recording_cannot_clear_two_functions");
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("state-transition-coverage").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name().0 == "counted_copy")
        .unwrap()
        .unit;
    let trial = Trial {
        row,
        unit,
        room: &room,
        catalog: &catalog,
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/measures/counted_copy/state-transition-coverage/cases.toml");
    let cases = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let original = cases["any"].lookalike.as_ref().unwrap();
    let mut untested = cases["any"].fault.clone().unwrap();
    untested.base = Some(original.files.clone());
    let judged = trial.judge(&untested).unwrap();
    assert!(
        matches!(judged.outcome, Outcome::Found { .. }),
        "{judged:?}"
    );
    assert_eq!(judged.crossings, [crate::measures::Crossing::NotComparable]);
    assert!(matches!(
        trial.judge(original).unwrap().outcome,
        Outcome::Clear { .. }
    ));
    let mut helper = original.clone();
    let source = helper.files.remove("src/data.py").unwrap();
    helper
        .files
        .insert("tests/helper.py".into(), source.clone());
    let report = helper.files.get_mut("run.counted.json").unwrap();
    *report = report.replace("src/data.py", "tests/helper.py");
    let mut duplicate = original.clone();
    duplicate.files.insert("src/other.py".into(), source);
    for case in [duplicate, helper] {
        assert!(matches!(
            trial.judge(&case).unwrap().outcome,
            Outcome::Unknown { .. }
        ));
    }
}

#[test]
fn fallback_and_normal_values_need_separate_observations() {
    let fixture = Fixture::new("fallback_and_normal_values");
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("fallback-looks-like-answer").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name().0 == "counted_copy")
        .unwrap()
        .unit;
    let trial = Trial {
        row,
        unit,
        room: &room,
        catalog: &catalog,
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/measures/counted_copy/fallback-looks-like-answer/cases.toml");
    let cases = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let fault = cases["any"].fault.as_ref().unwrap();
    let result = trial.judge(fault).unwrap();
    assert_eq!(result.crossings, [crate::measures::Crossing::Beyond]);
    let mut previous = fault.clone();
    previous.base = Some(fault.files.clone());
    previous.base.as_mut().unwrap().insert(
        "src/data.py".into(),
        "def price(value):\n    if value is None:\n        return 2\n    return value\n".into(),
    );
    assert_eq!(
        trial.judge(&previous).unwrap().crossings,
        [crate::measures::Crossing::Beyond]
    );
    let mut absent = fault.clone();
    absent.files.remove("run.counted.json");
    let Outcome::Unknown { open, .. } = trial.judge(&absent).unwrap().outcome else {
        panic!("missing report");
    };
    assert!(open.iter().any(|g| g.lines == Some(LineRange::one(3))));
    let raw = &fault.files["run.counted.json"];
    for (field, wrong) in [
        ("/calls/0/steps/0/1", serde_json::json!(1)),
        ("/calls/1/steps/0/1", serde_json::json!(0)),
        ("/comparison_suite", serde_json::json!("state-requests-v1")),
        ("/function", serde_json::json!("other")),
        ("/line", serde_json::json!(3)),
        ("/copy/finished", serde_json::json!(false)),
    ] {
        let mut bad = fault.clone();
        let mut data: serde_json::Value = serde_json::from_str(raw).unwrap();
        *data.pointer_mut(field).unwrap() = wrong;
        bad.files
            .insert("run.counted.json".into(), data.to_string());
        assert!(
            matches!(trial.judge(&bad).unwrap().outcome, Outcome::Unknown { .. }),
            "{field}"
        );
    }
}

#[test]
fn a_changed_fallback_guard_and_a_recording_for_an_unchanged_file() {
    let fixture = Fixture::new("guards_and_unrelated_reports");
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("fallback-looks-like-answer").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name().0 == "counted_copy")
        .unwrap()
        .unit;
    let trial = Trial {
        row,
        unit,
        room: &room,
        catalog: &catalog,
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/measures/counted_copy/fallback-looks-like-answer/cases.toml");
    let cases = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let mut guarded = cases["any"].fault.clone().unwrap();
    let mut base = guarded.files.clone();
    base.insert(
        "src/data.py".into(),
        guarded.files["src/data.py"].replace("is None", "is not None"),
    );
    guarded.base = Some(base);
    let first = trial.judge(&guarded).unwrap();
    let mut clear = cases["any"].lookalike.clone().unwrap();
    let code = clear.files["src/data.py"].clone();
    clear.files.insert("src/other.py".into(), code.clone());
    clear
        .base
        .as_mut()
        .unwrap()
        .insert("src/other.py".into(), code);
    let report = clear.files["run.counted.json"].replace("src/data.py", "src/other.py");
    clear.files.insert("other.fallback.json".into(), report);
    let second = trial.judge(&clear).unwrap();
    assert!(
        matches!(first.outcome, Outcome::Found { .. })
            && matches!(second.outcome, Outcome::Clear { .. }),
        "{first:?} {second:?}"
    );
    assert_eq!(first.crossings, [crate::measures::Crossing::NotComparable]);
}

#[test]
fn compare_work_only_for_the_same_examples_and_source_revisions() {
    let fixture = Fixture::new("same_examples_and_revisions");
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("property-test-growth").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name().0 == "counted_copy")
        .unwrap()
        .unit;
    let trial = Trial {
        row,
        unit,
        room: &room,
        catalog: &catalog,
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/measures/counted_copy/property-test-growth/cases.toml");
    let cases = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let fault = cases["any"].fault.as_ref().unwrap();
    let check = |case: &crate::parsers::facts::Case| trial.judge(case).unwrap();
    assert_eq!(check(fault).crossings, [crate::measures::Crossing::Beyond]);
    let broken = |case: &crate::parsers::facts::Case| {
        assert!(matches!(check(case).outcome, Outcome::Unknown { .. }));
    };
    let mut same = fault.clone();
    same.base
        .as_mut()
        .unwrap()
        .insert("src/data.py".into(), same.files["src/data.py"].clone());
    same.files.insert(
        "run.counted.base.json".into(),
        same.files["run.counted.json"].clone(),
    );
    same.files
        .insert("src/other.py".into(), "def extra():\n    return 7\n".into());
    assert!(matches!(check(&same).outcome, Outcome::Unchanged { .. }));
    let mut missing = fault.clone();
    missing.files.remove("run.counted.base.json");
    broken(&missing);
    let mut no_base = fault.clone();
    no_base.base = None;
    broken(&no_base);
    for target in ["src/data.py", "tests/data.json"] {
        let mut stale = fault.clone();
        stale
            .base
            .as_mut()
            .unwrap()
            .get_mut(target)
            .unwrap()
            .push('\n');
        broken(&stale);
    }
    for (field, wrong) in [
        ("/calls/0/steps/0/1", serde_json::json!(0)),
        ("/calls/1/steps/0/1", serde_json::json!(4_294_967_296_u64)),
        (
            "/comparison_suite",
            serde_json::json!("optional-integer-v1"),
        ),
        ("/line", serde_json::json!(2)),
        ("/function", serde_json::json!("other")),
        ("/recorded/finished", serde_json::json!(false)),
        ("/copy/tests/1/passed", serde_json::json!(false)),
    ] {
        for file in ["run.counted.json", "run.counted.base.json"] {
            let mut bad = fault.clone();
            let mut data: serde_json::Value = serde_json::from_str(&bad.files[file]).unwrap();
            *data.pointer_mut(field).unwrap() = wrong.clone();
            bad.files.insert(file.into(), data.to_string());
            broken(&bad);
        }
    }
}

#[test]
fn the_same_method_name_does_not_identify_a_property_target() {
    let fixture = Fixture::new("growth_methods");
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("property-test-growth").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name().0 == "counted_copy")
        .unwrap()
        .unit;
    let trial = Trial {
        row,
        unit,
        room: &room,
        catalog: &catalog,
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/measures/counted_copy/property-test-growth/cases.toml");
    let cases = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let mut case = cases["any"].fault.clone().unwrap();
    let first = "class A:\n    def largest(self, n, seed):\n        return max(n-1, seed)\n";
    let both = format!(
        "{first}class B:\n    def largest(self, n, seed):\n        return max(seed, n-1)\n"
    );
    case.base
        .as_mut()
        .unwrap()
        .insert("src/data.py".into(), first.into());
    case.files.insert("src/data.py".into(), both.clone());
    for (file, code, line) in [
        ("run.counted.json", both.as_str(), 5),
        ("run.counted.base.json", first, 2),
    ] {
        let mut data: serde_json::Value = serde_json::from_str(&case.files[file]).unwrap();
        data["line"] = serde_json::json!(line);
        for side in ["original", "copy", "recorded"] {
            data[side]["input"]["source"] = serde_json::json!(crate::sha256::hex(code.as_bytes()));
        }
        case.files.insert(file.into(), data.to_string());
    }
    assert!(matches!(
        trial.judge(&case).unwrap().outcome,
        Outcome::Unknown { .. }
    ));
}

#[test]
fn removing_the_break_that_limited_work_changes_the_function() {
    let fixture = Fixture::new("remove_break");
    let room = Room::open(fixture.root()).unwrap();
    let catalog = Catalog::load().unwrap();
    let row = catalog.find("property-test-growth").unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name().0 == "counted_copy")
        .unwrap()
        .unit;
    let trial = Trial {
        row,
        unit,
        room: &room,
        catalog: &catalog,
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/measures/counted_copy/property-test-growth/cases.toml");
    let cases = RowCases::read(&std::fs::read_to_string(&path).unwrap(), &path).unwrap();
    let mut case = cases["any"].fault.clone().unwrap();
    let old =
        case.files["src/data.py"].replace("    return value;", "        break\n    return value;");
    let file = "run.counted.base.json";
    let mut data: serde_json::Value = serde_json::from_str(&case.files[file]).unwrap();
    for side in ["original", "copy", "recorded"] {
        data[side]["input"]["source"] = serde_json::json!(crate::sha256::hex(old.as_bytes()));
    }
    case.base
        .as_mut()
        .unwrap()
        .insert("src/data.py".into(), old);
    case.files.insert(file.into(), data.to_string());
    assert_eq!(
        trial.judge(&case).unwrap().crossings,
        [crate::measures::Crossing::Beyond]
    );
}
