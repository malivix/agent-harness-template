//! Only equivalent index definitions in one ordered history can overlap.

use crate::engine::answer::{Newness, Outcome};
use crate::measures::shape::tests::judged;

const ROW: &str = "redundant-index";
pub(super) const CONFIG: (&str, &str) = (
    "harness/declared.toml",
    "[[database]]\nname='app'\ndialect='postgresql'\nversion=16\nmigrations='db'\n",
);
pub(super) const TABLE: (&str, &str) = (
    "db/1.sql",
    "CREATE TABLE items(a INTEGER, b INTEGER);\nCREATE INDEX pair ON items(a,b);\n",
);
const SHORT: (&str, &str) = ("db/10.sql", "CREATE INDEX shorter ON items(a);\n");

#[test]
fn a_renamed_database_cannot_count_the_same_history_twice() {
    let renamed = CONFIG.1.replace("'app'", "'new'");
    let now = [(CONFIG.0, renamed.as_str()), TABLE, SHORT];
    let outcome = judged(ROW, &now, Some(&[CONFIG, TABLE])).outcome;
    assert!(matches!(outcome, Outcome::Unknown { .. }), "{outcome:?}");
}

#[test]
fn the_shorter_key_is_new_then_inherited() {
    let files = [CONFIG, SHORT, TABLE];
    let earlier = [CONFIG, TABLE];
    for (base, expected) in [
        (earlier.as_slice(), Newness::New),
        (files.as_slice(), Newness::Old),
    ] {
        let outcome = judged(ROW, &files, Some(base)).outcome;
        let Outcome::Found { rows, open, .. } = outcome else {
            panic!("{outcome:?}")
        };
        assert!(open.is_empty(), "{open:?}");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, expected);
        let hit = &rows[0].0;
        assert_eq!(
            hit.place.path.as_deref(),
            Some(std::path::Path::new(SHORT.0))
        );
        assert!(hit.text.contains("shorter") && hit.text.contains("pair"));
    }
}

#[test]
fn uniqueness_direction_predicate_and_suffix_are_distinct() {
    for statement in [
        "CREATE UNIQUE INDEX one ON items(a);",
        "CREATE INDEX one ON items(b);",
        "CREATE INDEX one ON items(a DESC);",
        "CREATE INDEX one ON items(a) WHERE b = 1;",
    ] {
        let now = [CONFIG, TABLE, (SHORT.0, statement)];
        let answer = judged(ROW, &now, Some(&[CONFIG, TABLE])).outcome;
        assert!(
            matches!(answer, Outcome::Clear { .. }),
            "{statement}: {answer:?}"
        );
    }
}

#[test]
fn ambiguous_order_or_unread_syntax_is_open() {
    for extra in [
        ("db/01_other.sql", "CREATE INDEX i ON items(a);"),
        ("db/no_number.sql", "CREATE INDEX i ON items(a);"),
        ("db/2.sql", "CREATE INDEX ix ON items(lower(a));"),
        ("db/2.sql", "DO $$ BEGIN END $$;"),
    ] {
        let answer = judged(ROW, &[CONFIG, TABLE, extra], Some(&[CONFIG, TABLE])).outcome;
        assert!(
            matches!(answer, Outcome::Unknown { .. }),
            "{extra:?}: {answer:?}"
        );
    }
}

#[test]
fn separate_namespaces_and_access_methods_matter() {
    let sql = "CREATE SCHEMA library;\nCREATE SCHEMA depot;\n\
               CREATE TABLE library.stock(x INTEGER, y INTEGER);\n\
               CREATE TABLE depot.stock(x INTEGER, y INTEGER);\n\
               CREATE INDEX pair ON library.stock USING btree(x,y);";
    let db = ("db/1.sql", sql);
    let add = |statement| {
        judged(
            ROW,
            &[CONFIG, db, (SHORT.0, statement)],
            Some(&[CONFIG, db]),
        )
        .outcome
    };
    for statement in [
        "CREATE INDEX other ON depot.stock(x);",
        "CREATE INDEX other ON library.stock USING hash (x);",
        "CREATE INDEX other ON library.stock(x ASC NULLS FIRST);",
        "CREATE INDEX other ON library.stock(x) INCLUDE (y);",
    ] {
        let answer = add(statement);
        assert!(
            matches!(answer, Outcome::Clear { .. }),
            "{statement}: {answer:?}"
        );
    }
    let answer = add("CREATE INDEX shorter ON library.stock(x ASC NULLS LAST);");
    assert!(
        matches!(&answer,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::New)])),
        "{answer:?}"
    );
}

#[test]
fn covering_indexes_require_the_same_payload() {
    let pre = (
        "db/1.sql",
        "CREATE TABLE stock(a INTEGER, b INTEGER, c TEXT);\nCREATE INDEX ix ON stock (a) INCLUDE (c);",
    );
    let add = ("db/2.sql", "CREATE INDEX pair ON stock (a,b) INCLUDE (c);");
    let outcome = judged(ROW, &[CONFIG, pre, add], Some(&[CONFIG, pre])).outcome;
    assert!(
        matches!(&outcome,Outcome::Found{rows,..} if matches!(rows.as_slice(),[(_,Newness::New)])),
        "{outcome:?}"
    );
}

#[test]
fn renaming_a_table_or_column_keeps_the_old_overlap() {
    let source = (
        "db/1.sql",
        "CREATE TABLE t(a INT, b INT, c INT);\nCREATE INDEX first ON t(a) INCLUDE(c);\nCREATE INDEX second ON t(a,b) INCLUDE(c);",
    );
    for sql in [
        "ALTER TABLE t RENAME COLUMN a TO x;",
        "ALTER TABLE t RENAME COLUMN c TO x;",
        "ALTER TABLE t RENAME TO u;",
    ] {
        let now = [CONFIG, source, ("db/2.sql", sql)];
        let answer = judged(ROW, &now, Some(&[CONFIG, source])).outcome;
        assert!(
            matches!(&answer,Outcome::Found { rows, .. } if matches!(rows.as_slice(), [(_, Newness::Old)])),
            "{sql}: {answer:?}"
        );
    }
}

#[test]
fn an_unread_neighbor_is_not_a_migration() {
    let now = [CONFIG, TABLE, SHORT, ("db/broken.yaml", "a: [\n")];
    let answer = judged(ROW, &now, Some(&[CONFIG, TABLE])).outcome;
    assert!(
        matches!(&answer,Outcome::Found {rows,..} if matches!(rows.as_slice(), [(_, Newness::New)])),
        "{answer:?}"
    );
}

#[test]
fn a_new_identical_key_points_to_the_later_definition() {
    let add = ("db/2.sql", "CREATE INDEX twin ON items(a,b);");
    let answer = judged(ROW, &[CONFIG, TABLE, add], Some(&[CONFIG, TABLE])).outcome;
    let Outcome::Found { rows, .. } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(
        rows[0].0.place.path.as_deref(),
        Some(std::path::Path::new(add.0))
    );
}

#[test]
fn without_a_base_the_current_overlap_is_visible() {
    let answer = judged(ROW, &[CONFIG, TABLE, SHORT], None).outcome;
    assert!(
        matches!(&answer,Outcome::Found { rows, .. } if matches!(rows.as_slice(), [(_,Newness::NotKnown(_))])),
        "{answer:?}"
    );
}
