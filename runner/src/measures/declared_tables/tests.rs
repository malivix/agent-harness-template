//! Exercise the public table syntax and inspect the two kinds of evidence.
use crate::engine::answer::{Outcome, Reason};
use crate::measures::shape::tests::judged;
use crate::measures::{Catalog, RunWhen, run};

const ROW: &str = "decision-table-complete";
const HEADER: &str = "[[table]]\nname='post'\ncolumns={a=[true,false],b=[true,false]}\n";
fn check(text: &str) -> Outcome {
    judged(ROW, &[("harness/declared.toml", text)], None).outcome
}
fn issues(text: &str) -> Vec<String> {
    let out = check(text);
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    rows.into_iter().map(|(f, _)| f.text).collect()
}
fn uncertain(text: &str, reason: Reason) {
    let out = check(text);
    assert!(
        matches!(&out,Outcome::Unknown{why,..} if why.contains(&reason)),
        "{out:?}"
    );
}
#[test]
fn a_wildcard_can_cover_two_cases() {
    let s = format!("{HEADER}rows=[{{a=true,b='*',then=1}},{{a=false,b='*',then=2}}]");
    let out = check(&s);
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}
#[test]
fn a_balanced_total_can_hide_both_a_hole_and_a_collision() {
    let s = format!("{HEADER}rows=[{{a=true,b='*',then=1}},{{a='*',b=true,then=2}}]");
    let rows = issues(&s);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows.iter()
            .any(|t| t.contains("overlap") && t.contains('1') && t.contains('2')),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|t| t.contains("a=false") && t.contains("b=false")),
        "{rows:?}"
    );
}
#[test]
fn two_rules_with_the_same_result_can_still_overlap() {
    let rows = issues(&format!(
        "{HEADER}rows=[{{a='*',b='*',then=1}},{{a=false,b='*',then=1}}]"
    ));
    assert_eq!(rows.len(), 1);
    assert!(rows[0].contains("overlap"));
}
#[test]
fn three_values_are_not_boolean_and_the_order_is_stable() {
    let text = "[[table]]\nname='post'\ncolumns={n=[1,2,3],mode=['x','y']}\nrows=[{n=1, mode='*',then=1},{n=2,mode='*',then=2},{n=3,mode='x',then=3}]\n";
    let rows = issues(text);
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0].contains("n=3") && rows[0].contains("mode=") && rows[0].contains('y'),
        "{rows:?}"
    );
    assert_eq!(
        issues(&text.replace("n=[1,2,3],mode=['x','y']", "mode=['x','y'],n=[1,2,3]")),
        rows
    );
}
#[test]
fn absent_and_malformed_inputs_are_open() {
    uncertain("", Reason::NothingDeclared);
    for declaration in [
        "columns={a=[false,false]}",
        "columns={a=[]}",
        "columns={a=['*','x']}",
        "columns={a=[true,false]}\nrows=[{a=true}]",
        "columns={a=[true,false]}\nrows=[{a=1,then='x'}]",
        "columns={a=[true,false]}\nrows=[{then='x'}]",
        "columns={a=[true,false]}\nrows=[{a=false,b=2,then='x'}]",
    ] {
        uncertain(
            &format!("[[table]]\nname='post'\n{declaration}"),
            Reason::UnknownForm,
        );
    }
    uncertain(&HEADER.repeat(2), Reason::UnknownForm);
}
#[test]
fn the_product_is_bounded_before_counting() {
    let fields = (0..130)
        .map(|i| format!("c{i}=[true,false]"))
        .collect::<Vec<_>>()
        .join(",");
    uncertain(
        &format!("[[table]]\nname='post'\ncolumns={{{fields}}}"),
        Reason::TooLarge,
    );
}
#[test]
fn a_table_is_a_separate_request() {
    let c = Catalog::load().unwrap();
    let r = c.find(ROW).unwrap();
    assert!(!run::is_due(r, RunWhen::Verify));
    assert!(run::is_due(r, RunWhen::Schedule));
}
