//! Source counts are distinct from the outcomes of a proof run.

use crate::engine::answer::{Amount, Outcome};
use crate::measures::shape::tests::judged;

const RATIO: &str = "proof-code-ratio";

fn read(text: &str) -> Outcome {
    judged(RATIO, &[("src/lib.rs", text)], None).outcome
}

#[test]
fn two_proofs_can_name_the_same_function() {
    let source = r"
fn room(n: u8) -> u8 {
    // The limit counts places.
    8 - n
}
fn spare() {}
#[kani::proof]
fn low() {
    assert_eq!(room(0), 8);
}
#[kani::proof]
fn high() { assert_eq!(room(8), 0); }
";
    let answer = read(source);
    let Outcome::Found { rows, open, .. } = &answer else {
        panic!("missing proof counts: {answer:?}");
    };
    assert!(open.is_empty(), "{open:?}");
    let find = |name| {
        rows.iter()
            .find(|(row, _)| row.place.name.as_deref() == Some(name))
            .map(|(row, _)| row.sides.head.amount)
    };
    assert_eq!(find("proof lines"), Some(Amount::Count(4)));
    assert_eq!(find("product lines"), Some(Amount::Count(4)));
    assert_eq!(
        find("proof lines per product line"),
        Some(Amount::Number(1.0))
    );
    assert_eq!(
        find("functions named by proofs"),
        Some(Amount::Share { part: 1, whole: 2 })
    );
}

#[test]
fn a_proof_attribute_in_text_is_not_a_proof() {
    let sample =
        "/* #[kani::proof] */\nfn note() { let s = r#\"#[kani::proof]\"#; }\nfn normal() {}";
    assert!(matches!(read(sample), Outcome::Unknown { .. }));
}

#[test]
fn a_proof_without_product_code_has_no_ratio() {
    let answer = read("#[kani::proof]\nfn empty() { assert!(true); }\n");
    let Outcome::Found { rows, .. } = answer else {
        panic!("missing line counts");
    };
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|(r, _)| r.sides.head.amount == Amount::Count(0))
    );
}

#[test]
fn ignored_proofs_count_as_written_but_cannot_cover_a_target() {
    let source = "fn size() {}\n#[kani::proof]\n#[ignore]\nfn check() { size(); }";
    let Outcome::Found { rows, .. } = read(source) else {
        panic!("source counts missing");
    };
    assert!(
        rows.iter()
            .any(|(r, _)| r.sides.head.amount == Amount::Share { part: 0, whole: 1 })
    );
}

#[test]
fn a_conditional_proof_does_not_establish_a_share() {
    let source = "fn room() {}\n#[cfg(any())]\n#[kani::proof]\nfn hidden() { room(); }";
    assert!(matches!(read(source), Outcome::Unknown { .. }));
}

#[test]
fn ambiguous_targets_do_not_produce_a_ratio() {
    let source = "#[cfg(unix)] fn room() {}\n#[cfg(windows)] fn room() {}\n#[kani::proof]\nfn check() { room(); }";
    assert!(matches!(read(source), Outcome::Unknown { .. }));
}

#[test]
fn a_whole_project_count_keeps_file_identities() {
    let file = "fn room() {}\n#[kani::proof]\nfn check() { room(); room(); }";
    let files = [("a.rs", file), ("b.rs", "fn room() {}")];
    let answer = judged(RATIO, &files, None);
    let Outcome::Found { rows, .. } = answer.outcome else {
        panic!("no counts");
    };
    assert!(
        rows.iter()
            .any(|(r, _)| r.sides.head.amount == Amount::Share { part: 1, whole: 2 })
    );
}

#[test]
fn nested_helpers_do_not_give_a_proof_a_target() {
    let source = "fn size() {}\n#[kani::proof]\nfn check() { fn unused() { size(); } }";
    let Outcome::Found { rows, .. } = read(source) else {
        panic!("source counts missing");
    };
    assert!(
        rows.iter()
            .any(|(r, _)| r.sides.head.amount == Amount::Share { part: 0, whole: 1 })
    );
}

#[test]
fn conditional_attributes_do_not_turn_proof_code_into_product_code() {
    let source = "fn size() {}\n#[cfg_attr(kani, kani::proof)] fn maybe() { size(); }\n#[kani::proof] fn check() {}";
    assert!(matches!(read(source), Outcome::Unknown { .. }));
}

#[test]
fn a_shared_line_counts_once_per_kind_and_methods_are_excluded() {
    let source = "fn size() {} fn more() {} #[kani::proof] fn check() { size(); }\nstruct Foo; impl Foo { fn method() {} }";
    let answer = read(source);
    let Outcome::Found { rows, .. } = &answer else {
        panic!("{answer:?}");
    };
    assert_eq!(
        rows.iter()
            .filter(|(r, _)| r.sides.head.amount == Amount::Count(1))
            .count(),
        2
    );
    assert!(
        rows.iter()
            .any(|(r, _)| r.sides.head.amount == Amount::Share { part: 1, whole: 2 })
    );
}
