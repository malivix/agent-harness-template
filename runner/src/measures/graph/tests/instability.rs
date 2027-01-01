//! Package links and the direction of the change in instability.
use super::{changed, found, outcome, path_of};
use crate::engine::answer::{Amount, BaseValue, Outcome};
use crate::measures::{Catalog, RunWhen, run};
const ROW: &str = "instability-distance";

const BASE: [(&str, &str); 6] = [
    ("a/one.ts", "export interface A {}\n"),
    ("a/two.ts", "import './one';\nexport class A2 {}\n"),
    (
        "b/one.ts",
        "import '../c/one';\nimport '../e/one';\nexport class B {}\n",
    ),
    ("c/one.ts", "import '../a/one';\nexport class C {}\n"),
    ("d/one.ts", "import '../a/two';\nexport class D {}\n"),
    ("e/one.ts", "export class E {}\n"),
];

#[test]
fn separate_package_values_and_one_new_link_towards_greater_instability() {
    let c = Catalog::load().unwrap();
    let row = c.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
    let now = [
        ("a/one.ts", "import '../b/one';\nexport interface A {}\n"),
        (
            "a/two.ts",
            "import './one';\nimport '../b/one';\nexport class A2 {}\n",
        ),
    ];
    let rows = found(outcome(ROW, &changed(&BASE, &now)));
    assert_eq!(rows.len(), 16);
    let at = |path: &str, name: &str| {
        &rows
            .iter()
            .find(|(f, _)| path_of(f) == path && f.place.name.as_deref() == Some(name))
            .unwrap()
            .0
            .sides
    };
    let a = at("a", "instability");
    assert_eq!(a.head.amount, Amount::Share { part: 1, whole: 3 });
    assert!(
        matches!(a.bases.as_slice(),[BaseValue::Known{value,..}] if value.amount==Amount::Share{part:0,whole:2})
    );
    assert_eq!(
        at("a", "abstractness").head.amount,
        Amount::Share { part: 1, whole: 2 }
    );
    assert!((at("a", "distance").head.amount.as_number().unwrap() - 1.0 / 6.0).abs() < 1e-10);
    assert_eq!(
        at("b", "instability").head.amount,
        Amount::Share { part: 2, whole: 3 }
    );
    let hint = at("a/one.ts", "a -> b");
    assert_eq!(hint.head.amount, Amount::Count(1));
    assert_eq!(hint.bases, [BaseValue::Absent]);
}
#[test]
fn an_existing_link_does_not_become_new_when_the_target_adds_clients_or_imports() {
    let mut before = BASE;
    before[0] = ("a/one.ts", "import '../b/one';\nexport interface A {}\n");
    before[2] = ("b/one.ts", "export class B {}\n");
    let rows = found(outcome(ROW, &changed(&before, &[BASE[2]])));
    assert_eq!(rows.len(), 15);
}
#[test]
fn packages_without_links_still_have_abstractness_but_no_distance() {
    let files = [(
        "alone/a.py",
        "class A(abc.ABC): pass\nclass B(Protocol): pass\nclass C: pass\n",
    )];
    let answer = outcome(ROW, &changed(&files, &files));
    assert!(
        matches!(&answer,Outcome::Found{open,..} if !open.is_empty()),
        "{answer:?}"
    );
    let rows = found(answer);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("abstractness"));
    assert_eq!(
        rows[0].0.sides.head.amount,
        Amount::Share { part: 2, whole: 3 }
    );
}
#[test]
fn a_link_needs_no_types_to_measure_instability() {
    let files = [("a/a.py", "import b.b\n"), ("b/b.py", "x=4\n")];
    let rows = found(outcome(ROW, &changed(&files, &files)));
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|(f, _)| f.place.name.as_deref() == Some("instability"))
    );
}
#[test]
fn thirty_clients_and_an_abstract_class_with_a_comment_before_class() {
    let mut case = changed(
        &[
            ("core/base.ts", "export abstract /* base */ class Base {}\n"),
            (
                "outer/api.ts",
                "import '../leaf/one';\nexport class Api {}\n",
            ),
            ("leaf/one.ts", "export class Leaf {}\n"),
        ],
        &[(
            "core/base.ts",
            "import '../outer/api';\nexport abstract /* base */ class Base {}\n",
        )],
    );
    for i in 0..30 {
        let name = format!("user{i}/index.ts");
        let code = "import '../core/base';\nexport class Client {}\n".to_owned();
        case.files.insert(name.clone(), code.clone());
        case.base.as_mut().unwrap().insert(name, code);
    }
    let rows = found(outcome(ROW, &case));
    let at = |name: &str| {
        rows.iter()
            .find(|(f, _)| path_of(f) == "core" && f.place.name.as_deref() == Some(name))
            .unwrap()
            .0
            .sides
            .head
            .amount
    };
    assert_eq!(at("instability"), Amount::Share { part: 1, whole: 31 });
    assert_eq!(at("abstractness"), Amount::Share { part: 1, whole: 1 });
    assert_eq!(
        rows.iter()
            .filter(|(f, _)| f.place.name.as_deref() == Some("core -> outer"))
            .count(),
        1
    );
}
#[test]
fn a_package_rename_alone_is_no_new_dependency() {
    let mut before = BASE;
    before[0] = ("a/one.ts", "import '../b/one';\nexport interface A {}\n");
    let mut case = changed(
        &before,
        &[(
            "a/one.ts",
            "import '../renamed/one';\nexport interface A {}\n",
        )],
    );
    let text = case.files.remove("b/one.ts").unwrap();
    case.files.insert("renamed/one.ts".to_owned(), text);
    let answer = outcome(ROW, &case);
    assert!(
        matches!(&answer,Outcome::Found{open,..} if !open.is_empty()),
        "{answer:?}"
    );
    let rows = found(answer);
    assert_eq!(rows.len(), 15);
    assert!(rows.iter().all(|(f, _)| f.place.lines.is_none()));
}

#[test]
fn missing_targets_leave_package_counts_open() {
    let now = [(
        "a/one.ts",
        "import '../missing/one';\nexport interface A {}\n",
    )];
    assert!(matches!(
        outcome(ROW, &changed(&BASE, &now)),
        Outcome::Unknown { .. }
    ));
}
