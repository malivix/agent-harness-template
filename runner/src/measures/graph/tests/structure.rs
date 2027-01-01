//! Structure measures on small projects, independent of the report formatter.
use super::{changed, found, outcome, path_of};
use crate::engine::answer::{Amount, BaseValue, Comparison, Direction, Outcome, PairKind};
use crate::measures::{Catalog, RunWhen, run};
const POTENTIAL: &str = "potential-links";
const FOLDERS: &str = "modularity-turbomq";

#[test]
fn these_graph_traversals_are_opt_in() {
    let c = Catalog::load().unwrap();
    for name in [POTENTIAL, FOLDERS] {
        let r = c.find(name).unwrap();
        assert!(!run::is_due(r, RunWhen::Verify));
        assert!(run::is_due(r, RunWhen::Schedule));
    }
}

#[test]
fn opening_a_private_item_changes_possibilities_without_an_import() {
    let old = [
        ("a.py", "def _own(): pass\ndef open_a(): pass\n"),
        ("b.py", "def open_b(): pass\n"),
    ];
    let new = [("a.py", "def own(): pass\ndef open_a(): pass\n")];
    let rows = found(outcome(POTENTIAL, &changed(&old, &new)));
    assert_eq!(rows.len(), 1);
    let sides = &rows[0].0.sides;
    assert_eq!(sides.head.amount, Amount::Share { part: 6, whole: 6 });
    let [BaseValue::Known { value, .. }] = sides.bases.as_slice() else {
        panic!("no base")
    };
    assert_eq!(value.amount, Amount::Share { part: 5, whole: 6 });
    assert_eq!(sides.compare(Direction::Above), Comparison::Worse);
}

#[test]
fn go_files_in_the_same_package_can_reach_its_private_items() {
    let files = [
        ("go.mod", "module example.com/demo\n"),
        ("one/a.go", "package one\nfunc a() {}\n"),
        ("one/b.go", "package one\nfunc b() {}\n"),
        ("two/c.go", "package two\nfunc C() {}\n"),
    ];
    let rows = found(outcome(POTENTIAL, &changed(&files, &files)));
    assert_eq!(
        rows[0].0.sides.head.amount,
        Amount::Share { part: 4, whole: 6 }
    );
}

#[test]
fn explicit_python_exports_override_the_leading_underscore() {
    let before = [
        ("a.py", "def _one(): pass\ndef two(): pass\n__all__ = []\n"),
        ("b.py", "def three(): pass\n"),
    ];
    let now = [(
        "a.py",
        "def _one(): pass\ndef two(): pass\n__all__ = ['_one']\n",
    )];
    let rows = found(outcome(POTENTIAL, &changed(&before, &now)));
    let sides = &rows[0].0.sides;
    assert_eq!(sides.head.amount, Amount::Share { part: 5, whole: 6 });
    assert!(
        matches!(sides.bases.as_slice(), [BaseValue::Known{value,..}] if value.amount == Amount::Share{part:4,whole:6})
    );
    let dynamic = [("a.py", "def two(): pass\n__all__ = names()\n")];
    assert!(matches!(
        outcome(POTENTIAL, &changed(&before, &dynamic)),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn a_single_item_has_no_potential_share() {
    let files = [("a.py", "def run(): pass\n")];
    assert!(matches!(
        outcome(POTENTIAL, &changed(&files, &files)),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn a_crossing_import_reduces_the_share_of_both_folders() {
    let files = [
        ("a/one.ts", "import './two';\n"),
        ("a/two.ts", "export const x = 1;\n"),
        ("b/one.ts", "import './two';\n"),
        ("b/two.ts", "export const x = 2;\n"),
    ];
    let now = [(
        "a/one.ts",
        "import './two';\nimport '../b/one';\nimport '../b/one';\n",
    )];
    let rows = found(outcome(FOLDERS, &changed(&files, &now)));
    assert_eq!(rows.len(), 4);
    let mut seen = Vec::new();
    for (f, _) in rows {
        match f.place.name.as_deref().unwrap() {
            "Q" => assert!((f.sides.head.amount.as_number().unwrap() - 1.0 / 6.0).abs() < 1e-10),
            "TurboMQ" => {
                assert!((f.sides.head.amount.as_number().unwrap() - 4.0 / 3.0).abs() < 1e-10);
            }
            "inside share" => {
                seen.push(path_of(&f));
                assert_eq!(f.sides.head.amount, Amount::Share { part: 2, whole: 3 });
                assert_eq!(f.sides.compare(Direction::Below), Comparison::Worse);
            }
            _ => panic!("wrong measure"),
        }
    }
    seen.sort();
    assert_eq!(seen, ["a", "b"]);
}

#[test]
fn renamed_folder_keeps_its_old_share_and_an_isolate_has_none() {
    let before = [
        ("old/first.ts", "import './second';\n"),
        ("old/second.ts", "export const x = 1;\n"),
        ("alone/no_links.ts", "export const y = 2;\n"),
    ];
    let mut case = changed(&before, &[]);
    for file in ["first.ts", "second.ts"] {
        let text = case.files.remove(&format!("old/{file}")).unwrap();
        case.files.insert(format!("new/{file}"), text);
    }
    let rows = found(outcome(FOLDERS, &case));
    assert_eq!(rows.len(), 3);
    let (own, _) = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some("inside share"))
        .unwrap();
    assert_eq!(path_of(own), "new");
    let [
        BaseValue::Known {
            value,
            pair: PairKind::Guessed,
            path: Some(old),
        },
    ] = own.sides.bases.as_slice()
    else {
        panic!("missing move")
    };
    assert_eq!(&**old, std::path::Path::new("old"));
    assert_eq!(value.amount, Amount::Share { part: 2, whole: 2 });
    assert_eq!(own.sides.head.amount, value.amount);
}

#[test]
fn an_empty_graph_has_no_link_denominator() {
    let files = [
        ("a/one.ts", "export const x = 1;\n"),
        ("b/two.ts", "export const y = 2;\n"),
    ];
    assert!(matches!(
        outcome(FOLDERS, &changed(&files, &files)),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn an_unresolved_import_leaves_both_comparisons_open() {
    let files = [
        ("a/one.ts", "import './absent';\nexport const x = 1;\n"),
        ("b/two.ts", "export const y = 2;\n"),
    ];
    for row in [POTENTIAL, FOLDERS] {
        assert!(matches!(
            outcome(row, &changed(&files, &files)),
            Outcome::Unknown { .. }
        ));
    }
}
