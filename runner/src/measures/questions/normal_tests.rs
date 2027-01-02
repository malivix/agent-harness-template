use crate::engine::answer::{Newness, Outcome};
use crate::measures::shape::tests::judged;

const DATABASE: &str = "[[database]]\nname='app'\ndialect='postgresql'\nmigrations='db'\n";
const SCHEMA: (&str, &str) = (
    "db/1.sql",
    "CREATE TABLE orders(id INTEGER, customer INTEGER);\nCREATE TABLE customers(id INTEGER, city TEXT);\n",
);
const ADD: &str = "ALTER TABLE orders ADD COLUMN city TEXT;";
const TABLE: &str = "[[column_rule]]\ndatabase='app'\ntable='orders'\ncomplete=true\n";
const COPY: &str = "compare=[{field='city',other='customers.city'}]\n";
const PATH: &str = "harness/declared.toml";

fn inspect(migration: &str, rule: &str) -> Outcome {
    let settings = format!("{DATABASE}{rule}");
    judged(
        "normal-form",
        &[(PATH, &settings), SCHEMA, ("db/2.sql", migration)],
        Some(&[(PATH, DATABASE), SCHEMA]),
    )
    .outcome
}

#[test]
fn the_comparison_names_both_facts_without_asserting_they_are_the_same() {
    let got = inspect(ADD, &format!("{TABLE}{COPY}"));
    let Outcome::Found { rows, open, .. } = got else {
        panic!("{got:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    let (hit, age) = &rows[0];
    assert_eq!(*age, Newness::New);
    assert!(hit.text.contains("orders.city") && hit.text.contains("customers.city"));
    assert!(hit.text.contains("separate purpose") && !hit.text.contains(" or "));
    assert_eq!(hit.question.as_ref().unwrap().status, "Open");
    for rule in [
        "",
        TABLE,
        &format!(
            "{TABLE}{}",
            COPY.replace("customers.city", "customers.unknown")
        ),
    ] {
        assert!(!matches!(inspect(ADD, rule), Outcome::Found { .. }));
    }
}

#[test]
fn renamed_columns_are_old_even_with_a_new_comparison() {
    let rename = "ALTER TABLE orders RENAME COLUMN customer TO city;";
    assert!(!matches!(
        inspect(rename, &format!("{TABLE}{COPY}")),
        Outcome::Found { .. }
    ));
}

#[test]
fn the_determinant_must_be_a_key_unless_the_field_is_prime() {
    let rule = format!("{TABLE}dependencies=[{{by=['customer'],field='city'}}]\n");
    let got = inspect(ADD, &rule);
    let Outcome::Found { rows, .. } = got else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.text.contains("customer"));
    assert!(rows[0].0.text.contains("reason to store"));
    for more in [
        "{by=['city'],field='customer'}",
        "{by=['customer'],field='id'}",
    ] {
        let safe = rule.replace("}]\n", &format!("}}, {more}]\n"));
        assert!(matches!(inspect(ADD, &safe), Outcome::Clear { .. }));
    }
    assert!(matches!(
        inspect(ADD, &rule.replace("true", "false")),
        Outcome::Unknown { .. }
    ));
}
