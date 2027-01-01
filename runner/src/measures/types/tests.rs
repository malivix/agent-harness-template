//! Hand calculations for fields shared by methods.
use crate::engine::answer::{BaseValue, Finding, Outcome, Reason};
use crate::measures::{Catalog, Crossing, Judged, RunWhen, run};
use crate::parsers::facts::{Beside, Case};
use std::sync::LazyLock;

const PAIRS: &str = "lcom1";
const NORMAL: &str = "lcom-henderson-sellers";

pub(super) fn judged(id: &str, files: &[(&str, &str)], old: &[(&str, &str)]) -> Judged {
    static CATALOG: LazyLock<Catalog> = LazyLock::new(|| Catalog::load().unwrap());
    let row = CATALOG.find(id).unwrap();
    let own = |entries: &[(&str, &str)]| {
        entries
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect()
    };
    let case = Case {
        files: own(files),
        base: Some(own(old)),
        ..Case::default()
    };
    case.judge(row, &super::UNIT, Beside::NOTHING).unwrap()
}

pub(super) fn values(result: Judged) -> Vec<(Finding, Crossing)> {
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{:?}", result.outcome)
    };
    assert_eq!(rows.len(), result.crossings.len());
    rows.into_iter()
        .map(|(f, _)| f)
        .zip(result.crossings)
        .collect()
}

fn one(id: &str, code: &str, expected: f64) -> Crossing {
    let rows = values(judged(id, &[("a.py", code)], &[]));
    assert_eq!(rows.len(), 1);
    let value = rows[0].0.sides.head.amount.as_number().unwrap();
    assert!((value - expected).abs() < 1e-10, "{value} vs {expected}");
    rows[0].1
}

#[test]
fn shared_fields_count_once_for_each_pair_and_each_method() {
    let split = "class C:\n    x=0\n    y=0\n    def a(self): return self.x+self.x\n    def b(self): return self.x\n    def c(self): return self.y\n    def d(self): return self.y\n";
    // Four disjoint pairs, two that share. Two methods per field.
    one(PAIRS, split, 2.);
    one(NORMAL, split, 2. / 3.);
    let all = "class C:\n    x=0\n    def a(self): return self.x\n    def b(self): return self.x\n";
    one(PAIRS, all, 0.);
    one(NORMAL, all, 0.);
}

#[test]
fn unused_private_field_and_an_externally_read_field_are_distinct() {
    let code =
        "class C:\n    x=0\n    _y=0\n    def a(self): return self.x\n    def b(self): return 1\n";
    assert_eq!(one(NORMAL, code, 1.5), Crossing::Beyond);
    let public = code.replace("_y", "y");
    let rows = values(judged(
        NORMAL,
        &[("a.py", &public), ("use.py", "from a import C\nx=C().y\n")],
        &[],
    ));
    assert_eq!(rows[0].1, Crossing::NoMark);
}

#[test]
fn no_pairs_is_zero_and_an_empty_denominator_is_explicit() {
    let data = "class C:\n    x=0\n";
    one(PAIRS, data, 0.);
    for code in [
        data,
        "class C:\n    x=0\n    def a(self): return self.x\n",
        "class C:\n    def a(self): return 1\n    def b(self): return 2\n",
    ] {
        let result = judged(NORMAL, &[("a.py", code)], &[]);
        assert!(
            matches!(result.outcome,Outcome::Unknown{ref why,..} if why.contains(&Reason::Undefined)),
            "{result:?}"
        );
    }
}

#[test]
fn a_method_that_reads_no_fields_does_not_need_a_separate_field() {
    let code = "package demo\ntype C struct { x int }\nfunc (c C) A() int { return c.x }\nfunc (c C) B() int { return 1 }\nfunc (c C) D() int { return 2 }\n";
    let now = [("go.mod", "module example.com/demo\n"), ("c.go", code)];
    let rows = values(judged(PAIRS, &now, &[]));
    assert_eq!(rows.len(), 1);
    let finding = &rows[0].0;
    assert_eq!(finding.sides.head.amount.as_number(), Some(3.));
    assert_eq!(
        finding.text,
        "3 method pairs share no fields and 0 share at least one."
    );
}

#[test]
fn go_joins_methods_to_their_own_package_and_ignores_other_receivers() {
    let fields = "package demo\ntype C struct { x int; y int }\n";
    let methods = "package demo\nfunc (c C) A(other C) int { return c.x + other.y }\nfunc (d *C) B() int { return d.y }\n";
    let now = [
        ("go.mod", "module example.com/demo\n"),
        ("c.go", fields),
        ("m.go", methods),
    ];
    let old = methods.replace("d.y", "d.x");
    let mut before = now;
    before[2].1 = &old;
    let rows = values(judged(PAIRS, &now, &before));
    assert_eq!(rows.len(), 1);
    let sides = &rows[0].0.sides;
    assert_eq!(sides.head.amount.as_number(), Some(1.));
    assert!(
        matches!(sides.bases.as_slice(),[BaseValue::Known{value,..}] if value.amount.as_number()==Some(0.))
    );
}

#[test]
fn the_percentile_needs_thirty_types_and_growth() {
    let def = |i: usize, field: &str| {
        format!(
            "class C{i}:\n    x=0\n    y=0\n    def a(self): return self.x\n    def b(self): return self.{field}\n"
        )
    };
    for n in [29, 30] {
        let old: String = (0..n).map(|i| def(i, "x")).collect();
        let now = old.replacen("b(self): return self.x", "b(self): return self.y", 1);
        let rows = values(judged(PAIRS, &[("a.py", &now)], &[("a.py", &old)]));
        let pair = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some("C0"))
            .unwrap();
        assert_eq!(
            pair.1,
            if n == 30 {
                Crossing::Beyond
            } else {
                Crossing::TooFew
            }
        );
    }
}
#[test]
fn unknown_fields_do_not_count_as_disjoint() {
    let c =
        "class C:\n    x=0\n    def a(self): return self.x\n    def b(self): return self.missing\n";
    for id in [PAIRS, NORMAL] {
        let result = judged(id, &[("a.py", c)], &[]);
        assert!(
            matches!(result.outcome,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
            "{result:?}"
        );
    }
}

#[test]
fn sharing_a_field_past_the_first_word_counts() {
    use std::fmt::Write as _;
    let mut fields = String::new();
    for i in 0..100 {
        writeln!(fields, "    x{i}=0").unwrap();
    }
    let code = format!(
        "class C:\n{fields}    def a(self): return self.x99\n    def b(self): return self.x99\n"
    );
    one(PAIRS, &code, 0.);
    one(NORMAL, &code, 1.98);
}

#[test]
fn cohesion_never_adds_work_to_default_verification() {
    let catalog = Catalog::load().unwrap();
    for id in [PAIRS, NORMAL] {
        let row = catalog.find(id).unwrap();
        assert!(!run::is_due(row, RunWhen::Verify));
        assert!(run::is_due(row, RunWhen::Schedule));
    }
}
