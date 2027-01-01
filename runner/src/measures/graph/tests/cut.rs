//! A useful cut must leave no cycle. The cost is a count of references.
use super::{changed, found, outcome, path_of};
use crate::engine::answer::{BaseValue, Outcome};
use crate::measures::{Catalog, RunWhen, run};

const ROW: &str = "cheapest-cycle-cut";

#[test]
fn the_cut_is_requested_separately() {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
}

#[test]
fn one_reference_is_cheaper_than_twenty() {
    let a = format!(
        "import b\ndef start():\n    pass\ndef run():\n{}",
        "    b.middle()\n".repeat(20)
    );
    let b = format!("import c\ndef middle():\n{}", "    c.leaf()\n".repeat(20));
    let base = [
        ("a.py", a.as_str()),
        ("b.py", b.as_str()),
        ("c.py", "def leaf():\n    pass\n"),
    ];
    let end = [("c.py", "import a\ndef leaf():\n    a.start()\n")];
    let rows = found(outcome(ROW, &changed(&base, &end)));
    assert_eq!(rows.len(), 1);
    let hit = &rows[0].0;
    assert_eq!(path_of(hit), "c.py");
    assert_eq!(hit.place.lines.unwrap().first, 1);
    assert!(hit.place.name.as_deref().unwrap().contains("a.py"));
    assert_eq!(hit.sides.head.amount.as_number(), Some(1.0));
    assert!(
        matches!(hit.sides.bases.as_slice(),[BaseValue::Known{value,..}] if value.amount.as_number()==Some(0.0))
    );
}

#[test]
fn two_cycles_need_two_cuts_even_if_they_are_connected() {
    let files = [
        ("a.py", "import b\n"),
        ("b.py", "import a\nimport c\n"),
        ("c.py", "import d\n"),
        ("d.py", "import c\n"),
    ];
    let rows = found(outcome(ROW, &changed(&files, &files)));
    assert_eq!(rows.len(), 1);
    let hit = &rows[0].0;
    assert_eq!(hit.sides.head.amount.as_number(), Some(2.0));
    assert!(
        matches!(hit.sides.bases.as_slice(),[BaseValue::Known{value,..}] if value.amount==hit.sides.head.amount)
    );
    assert_eq!(
        hit.place.name.as_deref().unwrap().matches(" -> ").count(),
        2
    );
}

#[test]
fn no_cut_in_a_diamond_or_a_self_import() {
    let files = [
        ("a.py", "import a\nimport b\nimport c\n"),
        ("b.py", "import d\n"),
        ("c.py", "import d\n"),
        ("d.py", "size = 1\n"),
    ];
    assert!(matches!(
        outcome(ROW, &changed(&files, &files)),
        Outcome::Unchanged { others: 1, .. }
    ));
}

#[test]
fn resolved_calls_at_the_base_also_have_a_cost() {
    let before = [
        ("a.py", "import b\ndef start():\n    b.run()\n    b.run()\n"),
        ("b.py", "import a\ndef run():\n    a.start()\n"),
    ];
    let now = [(
        "b.py",
        "import a\ndef run():\n    a.start()\n    a.start()\n",
    )];
    let rows = found(outcome(ROW, &changed(&before, &now)));
    let sides = &rows[0].0.sides;
    assert_eq!(sides.head.amount.as_number(), Some(2.0));
    assert!(
        matches!(sides.bases.as_slice(), [BaseValue::Known{value,..}] if value.amount.as_number()==Some(1.0))
    );
}

#[test]
fn two_cycles_sharing_one_import_can_use_the_same_cut() {
    let files = [
        ("a.py", "import b\n"),
        ("b.py", "import c\nimport d\n"),
        ("c.py", "import a\n"),
        ("d.py", "import a\n"),
    ];
    let reorder = [("b.py", "import d\nimport c\n")];
    let rows = found(outcome(ROW, &changed(&files, &reorder)));
    let hit = &rows[0].0;
    assert_eq!(hit.place.name.as_deref(), Some("a.py -> b.py (1)"));
    assert_eq!(hit.sides.head.amount.as_number(), Some(1.0));
    assert!(
        matches!(hit.sides.bases.as_slice(), [BaseValue::Known{value,..}] if *value == hit.sides.head)
    );
}

#[test]
fn the_order_does_not_depend_on_the_spelling_order_of_imports() {
    for seed in 0..super::ROUNDS {
        let made = super::Made::new(seed);
        let mut case = made.case();
        case.base = Some(case.files.clone());
        for text in case.files.values_mut() {
            *text = text.split_inclusive('\n').rev().collect();
        }
        let result = outcome(ROW, &case);
        if matches!(result, Outcome::Unchanged { .. }) {
            continue;
        }
        let rows = found(result);
        let sides = &rows[0].0.sides;
        assert!(
            matches!(sides.bases.as_slice(),[BaseValue::Known{value,..}] if *value==sides.head),
            "seed {seed}: {sides:?}"
        );
    }
}

#[test]
fn ties_between_eight_modules_use_paths_not_import_order() {
    let graph = ["24", "026", "37", "5", "3", "07", "145", "14"];
    let files = |reverse: bool| {
        graph
            .iter()
            .enumerate()
            .map(|(i, targets)| {
                let mut ids: Vec<_> = targets.chars().collect();
                if reverse {
                    ids.reverse();
                }
                let lines = ids
                    .into_iter()
                    .map(|j| format!("import {{ symbol{j} }} from './n{j}';\n"));
                let text = lines
                    .chain([format!("export const symbol{i} = 1;\n")])
                    .collect();
                (format!("n{i}.ts"), text)
            })
            .collect()
    };
    let case = crate::parsers::facts::Case {
        files: files(true),
        base: Some(files(false)),
        ..Default::default()
    };
    let rows = found(outcome(ROW, &case));
    let sides = &rows[0].0.sides;
    assert!(matches!(sides.bases.as_slice(),[BaseValue::Known{value,..}] if *value==sides.head));
}

#[test]
fn doubtful_calls_in_a_cycle_leave_its_weight_open() {
    let files = [
        ("a.py", "import b\ndef start(obj):\n    obj.unknown()\n"),
        ("b.py", "import a\n"),
    ];
    assert!(matches!(
        outcome(ROW, &changed(&files, &files)),
        Outcome::Unknown { .. }
    ));
}

#[test]
fn incomplete_links_leave_a_cut_open() {
    let files = [("a.ts", "import './b';\n"), ("b.ts", "import './a';\n")];
    let gone = [("b.ts", "import './a';\nimport './gone';\n")];
    assert!(matches!(
        outcome(ROW, &changed(&files, &gone)),
        Outcome::Unknown { .. }
    ));
}
