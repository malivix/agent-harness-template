//! Replacements must agree within one commit and across the right language.
use super::{Beside, Case, Catalog, Newness, Outcome};
use serde_json::{Value, json};

const ROW: &str = "half-finished-move";

fn change(patches: &Value, old: &str, new: &str) -> Outcome {
    let code =
        |body: &str| format!("def slow(x): pass\ndef quick(x): pass\ndef run():\n    {body}\n");
    let case: Case = serde_json::from_value(json!({
        "base":{"app.py":code(old)}, "files":{"app.py":code(new)}, "patches":patches
    }))
    .unwrap();
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(ROW).unwrap(),
        &super::super::UNIT,
        Beside::NOTHING,
    )
    .unwrap()
    .outcome
}

fn moves(n: usize) -> Value {
    json!(["lib.py", "slow(0)\n".repeat(n), "quick(0)\n".repeat(n)])
}

fn clear(patches: &Value) {
    let answer = change(patches, "pass", "slow(4)");
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}

#[test]
fn three_sites_in_one_commit_can_span_files_and_hunks() {
    let answer = change(
        &json!([[moves(2), ["app.py", "slow(1)", "quick(1)"]]]),
        "slow(3)",
        "slow(3)\n    slow(4)",
    );
    let Outcome::Found { rows, open, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(open, vec![]);
    assert_eq!(rows[0].1, Newness::New);
    assert_eq!(rows[0].0.place.lines.unwrap().first, 5);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("slow"));
    assert!(rows[0].0.text.contains("quick"));
}

#[test]
fn one_two_or_split_moves_are_not_a_pattern() {
    clear(&json!([[moves(1)]]));
    clear(&json!([[moves(2)]]));
    clear(&json!([[moves(2)], [moves(2)]]));
    clear(&json!([[
        moves(2),
        ["lib.py", "slow(4)", ""],
        ["other.py", "", "quick(4)"]
    ]]));
}

#[test]
fn other_languages_and_non_calls_do_not_count() {
    for (path, before, after) in [
        ("lib.go", "slow(1)", "quick(1)"),
        ("lib.py", "# slow(1)", "# quick(1)"),
        ("lib.py", "print('slow(1)')", "print('quick(1)')"),
        ("lib.py", "def slow(x):", "def quick(x):"),
    ] {
        clear(&json!([[moves(2), [path, before, after]]]));
    }
}

#[test]
fn undoing_the_move_retires_the_direction() {
    clear(&json!([
        [moves(3)],
        [["lib.py", "quick(1)\n".repeat(3), "slow(1)\n".repeat(3)]]
    ]));
}

#[test]
fn changing_arguments_or_adding_the_new_way_is_fine() {
    for call in ["slow(4)", "quick(3)"] {
        let answer = change(&json!([[moves(3)]]), "slow(3)", call);
        assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
    }
}

#[test]
fn an_unrelated_missing_link_cannot_hide_a_certain_move() {
    let answer = change(&json!([[moves(3)]]), "absent()", "absent()\n    slow(4)");
    assert!(matches!(answer, Outcome::Found { .. }), "{answer:?}");
}

#[test]
fn an_unknown_receiver_cannot_prove_an_old_call() {
    let answer = change(&json!([[moves(3)]]), "pass", "other.slow(4)");
    assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
}

#[test]
fn an_unrelated_dynamic_method_in_an_unchanged_module_is_not_a_gap() {
    let extra = "def render(): pass\ndef display(obj): obj.render()\n";
    for body in ["slow(4)", "quick(4)"] {
        let code = "def slow(x): pass\ndef quick(x): pass\ndef run():\n    ";
        let case: Case = serde_json::from_value(json!({
            "base":{"app.py":format!("{code}pass"),"old.py":extra},
            "files":{"app.py":format!("{code}{body}"),"old.py":extra},
            "patches":[[moves(3)]]
        }))
        .unwrap();
        let catalog = Catalog::load().unwrap();
        let answer = case
            .judge(
                catalog.find(ROW).unwrap(),
                &super::super::UNIT,
                Beside::NOTHING,
            )
            .unwrap()
            .outcome;
        if body == "slow(4)" {
            assert!(matches!(answer, Outcome::Found { .. }), "{answer:?}");
        } else {
            assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
        }
    }
}
