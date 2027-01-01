//! Compare the actual service graph on each side.
use crate::engine::answer::{Amount, Outcome};
use crate::measures::{Crossing, Judged, shape::tests::judged};
const ROW: &str = "service-coupling-indices";
const PATH: &str = "harness/declared.toml";
const SIMPLE: &str = "[[service]]\nname='a'\ncalls=[{to='b'}]\n[[service]]\nname='b'\n";
fn run(before: &str, head: &str) -> Judged {
    judged(ROW, &[(PATH, head)], Some(&[(PATH, before)]))
}
fn counts(got: &Judged, key: &str) -> (Amount, Crossing) {
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    let mut matched = rows
        .iter()
        .zip(&got.crossings)
        .filter(|((f, _), _)| f.place.name.as_deref() == Some(key));
    let ((found, _), mark) = matched.next().unwrap_or_else(|| panic!("{got:?}"));
    assert!(matched.next().is_none());
    assert!(found.place.lines.is_some());
    (found.sides.head.amount, *mark)
}
#[test]
fn mutual_neighbors_are_counted_separately() {
    let both = format!("{SIMPLE}calls=[{{to='a'}}]\n");
    let got = run(SIMPLE, &both);
    for key in ["a incoming", "a mutual", "b outgoing", "b mutual"] {
        assert_eq!(counts(&got, key), (Amount::Count(1), Crossing::Beyond));
    }
    for key in ["a outgoing", "b incoming"] {
        assert_eq!(counts(&got, key), (Amount::Count(1), Crossing::Within));
    }
}
#[test]
fn duplicates_self_and_file_order_do_not_create_neighbors() {
    let head = "[[service]]\nname='b'\n[[service]]\nname='a'\ncalls=[{to='b'},{to='a'},{to='b',optional=true}]\n";
    let got = run(SIMPLE, head);
    assert_eq!(
        counts(&got, "a outgoing"),
        (Amount::Count(1), Crossing::Within)
    );
    assert_eq!(
        counts(&got, "a mutual"),
        (Amount::Count(0), Crossing::Within)
    );
    assert_eq!(
        counts(&got, "a incoming"),
        (Amount::Count(0), Crossing::Within)
    );
    assert_eq!(got.crossings, [Crossing::Within; 6]);
}
#[test]
fn ambiguity_or_a_missing_service_leaves_a_gap() {
    for text in [
        "",
        "[[service]]\nname='a'\ncalls=[{to='b'}]\n",
        "[[service]]\nname='a'\n[[service]]\nname='a'\n",
    ] {
        let got = run(SIMPLE, text);
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}
#[test]
fn first_declarations_have_values_without_an_invented_increase() {
    let got = judged(ROW, &[(PATH, SIMPLE)], Some(&[]));
    assert_eq!(
        counts(&got, "a outgoing"),
        (Amount::Count(1), Crossing::Within)
    );
    assert_eq!(got.crossings, [Crossing::Within; 6]);
}
#[test]
fn changing_a_name_is_not_a_comparison_to_a_different_service() {
    let renamed = SIMPLE.replace("'b'", "'d'");
    let got = run(SIMPLE, &renamed);
    assert_eq!(
        counts(&got, "d incoming"),
        (Amount::Count(1), Crossing::Within)
    );
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!()
    };
    let found = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some("d incoming"))
        .unwrap();
    assert_eq!(
        found.0.sides.bases,
        [crate::engine::answer::BaseValue::Absent]
    );
}
#[test]
fn an_invalid_current_declaration_is_not_a_complete_graph() {
    let invalid = format!("{SIMPLE}[[services]]\nname='c'\n");
    let got = run(SIMPLE, &invalid);
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}
mod availability;
mod cuts;
mod cycles;
mod price;
mod retries;
mod slack;
