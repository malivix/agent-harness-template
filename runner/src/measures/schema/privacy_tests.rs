//! Check declarations against names, without inspecting any table rows.

use super::tests::{CONFIG, TABLE};
use crate::engine::answer::{Newness, Outcome};
use crate::measures::shape::tests::judged;

const ROW: &str = "personal-columns-without-purpose";

fn inspect(migration: &str, data: &str) -> Outcome {
    let settings = format!("{}{data}", CONFIG.1);
    let now = [
        (CONFIG.0, settings.as_str()),
        TABLE,
        ("db/2.sql", migration),
    ];
    judged(ROW, &now, Some(&[CONFIG, TABLE])).outcome
}

#[test]
fn classification_includes_new_fields_and_excludes_similar_names() {
    let answer = inspect(
        "ALTER TABLE items ADD COLUMN file_name TEXT;\n\
         ALTER TABLE items ADD COLUMN birth_date DATE;",
        "",
    );
    let Outcome::Found { rows, open, .. } = answer else {
        panic!("{answer:?}");
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, Newness::New);
    assert_eq!(rows[0].0.place.lines.unwrap().first, 2);
    assert!(rows[0].0.text.contains("items.birth_date"));
}

#[test]
fn purpose_and_retention_belong_to_the_exact_column() {
    let sql = "ALTER TABLE items ADD COLUMN email TEXT;";
    let complete = "[[data]]\nfield='items.email'\npurpose='contact'\nkeep_days=30\n";
    for data in [
        complete.replace("items", "other"),
        complete.replace("keep_days=30", ""),
        complete.replace("contact", " "),
    ] {
        let answer = inspect(sql, &data);
        assert!(
            matches!(&answer, Outcome::Found { rows, .. } if rows.len()==1),
            "{answer:?}"
        );
    }
    let answer = inspect(sql, complete);
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}

#[test]
fn explicit_classification_needs_retention_too() {
    let data = "[[data]]\nfield='labels.code'\npurpose='identification'\n";
    let create = "CREATE TABLE labels(code TEXT);";
    let answer = inspect(create, data);
    assert!(
        matches!(&answer, Outcome::Found {rows,..} if rows.len()==1 && rows[0].0.text.contains("labels.code")),
        "{answer:?}"
    );
    let dropped = inspect(&format!("{create}\nDROP TABLE labels;"), data);
    assert!(matches!(dropped, Outcome::Clear { .. }), "{dropped:?}");
}

#[test]
fn identical_table_names_in_separate_schemas_stay_separate() {
    let sql = "CREATE TABLE west.items(email TEXT);\nCREATE TABLE east.items(email TEXT);";
    let answer = inspect(
        sql,
        "[[data]]\nfield='west.items.email'\npurpose='contact'\nkeep_days=30\n",
    );
    assert!(
        matches!(&answer, Outcome::Found {rows,..} if rows.len()==1 && rows[0].0.text.contains("east.items.email")),
        "{answer:?}"
    );
}

#[test]
fn renaming_a_relation_does_not_add_a_second_personal_column() {
    let first = ("db/1.sql", "CREATE TABLE accounts(email TEXT);");
    let change = ("db/2.sql", "ALTER TABLE accounts RENAME TO archive;");
    let answer = judged(ROW, &[CONFIG, first, change], Some(&[CONFIG, first])).outcome;
    assert!(
        matches!(&answer, Outcome::Found {rows,..} if matches!(rows.as_slice(), [(_,Newness::Old)])),
        "{answer:?}"
    );
}

#[test]
fn reusing_a_name_after_a_rename_does_not_reuse_its_history() {
    let first = ("db/1.sql", "CREATE TABLE accounts(email TEXT);");
    for sql in [
        "ALTER TABLE accounts RENAME COLUMN email TO phone; ALTER TABLE accounts ADD COLUMN email TEXT;",
        "ALTER TABLE accounts RENAME TO people; CREATE TABLE accounts(email TEXT);",
    ] {
        let answer = judged(
            ROW,
            &[CONFIG, first, ("db/2.sql", sql)],
            Some(&[CONFIG, first]),
        )
        .outcome;
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        assert_eq!(rows.len(), 2);
        let fresh: Vec<_> = rows
            .iter()
            .filter(|(_, age)| *age == Newness::New)
            .collect();
        assert_eq!(fresh.len(), 1, "{sql}: {rows:?}");
        assert!(fresh[0].0.text.contains("accounts.email"));
    }
}
