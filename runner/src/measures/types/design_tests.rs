//! Project-level class ratios and their independent normalized comparisons.
use super::tests::{judged, values};
use crate::engine::answer::{Outcome, Reason};
use crate::measures::{Catalog, Crossing, RunWhen, run};
use crate::parsers::facts::{Beside, Case, CaseRun};

const MOOD: &str = "mood-factors";
const QUALITY: &str = "qmood";
const PY: &str = "class A:\n    _h:int\n    x:int\n    def work(self,t:int): return t\n    def extra(self,t:int): return t\nclass B(A):\n    _v:int\n    def work(self,t:int): return t+1\nclass C:\n    _owner:A\n    def view(self,t:int): return t\n";
const TS: &str = "class A { protected h:number; x:number; work(t:number){return t;} extra(t:number){return t;} }\nclass B extends A { private v:number; work(t:number){return t+1;} }\nclass C { private owner:A; view(t:number){return t;} }\n";
const FACTORS: [(&str, f64); 6] = [
    ("MHF", 0.),
    ("AHF", 0.625),
    ("MIF", 0.2),
    ("AIF", 1. / 3.),
    ("PF", 0.5),
    ("CF", 0.25),
];
const SAME: [(&str, f64); 6] = [
    ("Reusability", 1.),
    ("Flexibility", 1.),
    ("Understandability", -0.99),
    ("Functionality", 1.),
    ("Extendibility", 1.),
    ("Effectiveness", 1.),
];

fn check(row: &str, path: &str, src: &str, base: &str, want: &[(&str, f64)]) {
    let rows = values(judged(row, &[(path, src)], &[(path, base)]));
    assert_eq!(rows.len(), want.len(), "{rows:?}");
    for (name, expected) in want {
        let (f, mark) = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(*name))
            .unwrap_or_else(|| panic!("{name} missing from {rows:?}"));
        let got = f.sides.head.amount.as_number().unwrap();
        assert!(
            (got - expected).abs() < 1e-10,
            "{name} got {got} expected {expected}"
        );
        assert_eq!(*mark, Crossing::NoMark);
        assert!(
            f.text.contains(if row == MOOD { " of " } else { " × " }),
            "{f:?}"
        );
    }
}

#[test]
fn visibility_inheritance_overrides_and_clients_have_their_own_denominators() {
    check(MOOD, "a.py", PY, "", &FACTORS);
    check(MOOD, "a.ts", TS, "", &FACTORS);
    let mut want = FACTORS;
    want[1].1 = 0.375;
    check(MOOD, "a.py", &PY.replace("_owner", "owner"), PY, &want);
}
#[test]
fn private_members_do_not_travel_and_renamed_methods_do_not_override() {
    let src = "class A { private a:number; private f() {} g() {} }\nclass B extends A { f() {} }\nclass C {}";
    check(
        MOOD,
        "a.ts",
        src,
        "",
        &[
            ("MHF", 1. / 3.),
            ("AHF", 1.),
            ("MIF", 0.25),
            ("AIF", 0.),
            ("PF", 0.),
            ("CF", 0.),
        ],
    );
}
#[test]
fn diamonds_share_a_definition_and_each_descendant_counts_once() {
    let src = "class A:\n    x:int\n    def f(self): return 1\nclass B(A): pass\nclass C(A): pass\nclass D(B,C):\n    def f(self): return 2\n";
    check(
        MOOD,
        "a.py",
        src,
        "",
        &[
            ("MHF", 0.),
            ("AHF", 0.),
            ("MIF", 0.5),
            ("AIF", 0.75),
            ("PF", 1. / 3.),
            ("CF", 0.),
        ],
    );
}
#[test]
fn absent_opportunities_and_unresolved_parents_are_not_zeroes() {
    let src = "class A:\n    def f(self): return 1\nclass B: pass\n";
    check(
        MOOD,
        "a.py",
        src,
        "",
        &[("MHF", 0.), ("MIF", 0.), ("CF", 0.)],
    );
    check(
        MOOD,
        "a.py",
        &src.replace("class B:", "class B(Missing):"),
        "",
        &[("MHF", 0.)],
    );
}
#[test]
fn renaming_a_type_changes_none_of_the_six_comparisons() {
    for (path, src) in [("a.py", PY), ("a.ts", TS)] {
        check(QUALITY, path, &src.replace('A', "Root"), src, &SAME);
    }
}
#[test]
fn one_more_typed_neighbor_only_changes_the_terms_using_coupling() {
    let mut want = SAME;
    for (i, d) in [(0, 0.125), (1, 0.125), (2, 0.165), (4, 0.25)] {
        want[i].1 -= d;
    }
    check(
        QUALITY,
        "a.py",
        &PY.replace("def view(self,t:int)", "def view(self,t:B)"),
        PY,
        &want,
    );
}
#[test]
fn a_zero_polymorphism_baseline_only_blocks_dependent_results() {
    let no_override = PY.replace(
        "def work(self,t:int): return t+1",
        "def other(self,t:int): return t+1",
    );
    check(QUALITY, "a.py", PY, &no_override, &[SAME[0]]);
    let j = judged(QUALITY, &[("a.py", PY)], &[]);
    assert!(
        matches!(j.outcome,Outcome::Unknown{ref why,..} if why.contains(&Reason::Undefined)),
        "{j:?}"
    );
}
#[test]
fn twenty_exact_readings_of_the_same_factor_are_required() {
    let catalog = Catalog::load().unwrap();
    let mut run: CaseRun = serde_json::from_str("{}").unwrap();
    run.values = vec![(
        MOOD.into(),
        "AHF".into(),
        serde_json::json!({"bound":"exact","number":0.5}),
    )];
    for times in [19, 20] {
        run.times = times;
        let case = Case {
            files: [("a.py".into(), PY.into())].into(),
            runs: vec![run.clone()],
            ..Default::default()
        };
        let rows = values(
            case.judge(catalog.find(MOOD).unwrap(), &super::UNIT, Beside::NOTHING)
                .unwrap(),
        );
        for (f, _) in rows {
            assert_eq!(
                f.text.contains("change +0.1250"),
                times == 20 && f.place.name.as_deref() == Some("AHF"),
                "{f:?}"
            );
        }
    }
}
#[test]
fn project_class_measures_stay_off_the_default_path() {
    let catalog = Catalog::load().unwrap();
    for name in [MOOD, QUALITY] {
        let row = catalog.find(name).unwrap();
        assert!(!run::is_due(row, RunWhen::Verify));
        assert!(run::is_due(row, RunWhen::Schedule));
        assert!(super::ROWS.iter().any(|(ids, _)| ids.contains(&row.id)));
    }
}

#[test]
fn static_methods_do_not_change_instance_ratios() {
    for head in [
        "def make():",
        "def make(value:int):",
        "async def make(value:int):",
    ] {
        let more = format!("    @staticmethod\n    {head} return 1\n    def work");
        check(
            MOOD,
            "a.py",
            &PY.replacen("    def work", &more, 1),
            PY,
            &FACTORS,
        );
    }
}
