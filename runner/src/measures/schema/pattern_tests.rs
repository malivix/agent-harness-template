//! Each pattern gets one count and the first matching statement.

use crate::engine::answer::{Outcome, Reason};
use crate::measures::shape::tests::judged;

fn query(sql: &str) -> Outcome {
    judged("sql-smells", &[("src/q.sql", sql)], None).outcome
}

#[test]
fn three_patterns_keep_separate_counts_and_locations() {
    let answer = query(
        "SELECT * FROM stock;\n\
         SELECT DISTINCT s.* FROM stock AS s WHERE s.title LIKE '%box';\n\
         SELECT n FROM stock ORDER BY random();",
    );
    let Outcome::Found { rows, open, .. } = answer else {
        panic!("{answer:?}");
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 3);
    for (name, count, line) in [
        ("wildcard projection", 2, 1),
        ("leading wildcard", 1, 2),
        ("random order", 1, 3),
    ] {
        let (hit, _) = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(hit.place.lines.unwrap().first, line);
        assert!(hit.text.starts_with(&count.to_string()), "{hit:?}");
    }
}

#[test]
fn stars_in_other_contexts_and_escaped_patterns_stay_clear() {
    for statement in [
        "SELECT EXISTS (SELECT * FROM entries);",
        "SELECT v FROM t WHERE NOT EXISTS (SELECT q.* FROM q);",
        "SELECT count(*), a * b FROM t;",
        "SELECT 'SELECT *', 'ORDER BY random()' FROM t; -- LIKE '%x'",
        r"SELECT a FROM t WHERE a LIKE '\%ok' OR b LIKE '!_ok' ESCAPE '!';",
        "SELECT a FROM t WHERE a LIKE 'key%' ORDER BY random_value;",
    ] {
        let answer = query(statement);
        assert!(
            matches!(answer, Outcome::Clear { .. }),
            "{statement}: {answer:?}"
        );
    }
}

#[test]
fn dynamic_statements_and_patterns_leave_an_open_question() {
    for sql in [
        "DO $$ BEGIN END $$;",
        "SELECT id FROM t WHERE name LIKE $1;",
        "SELECT id FROM t WHERE name LIKE '' || $1;",
        "SELECT id FROM t WHERE name LIKE '%' || $1 ESCAPE '%';",
    ] {
        let answer = query(sql);
        assert!(
            matches!(&answer, Outcome::Unknown { why, .. } if why.contains(&Reason::UnknownForm)),
            "{sql}: {answer:?}"
        );
    }
}

#[test]
fn dynamic_sql_does_not_hide_a_supported_statement() {
    let answer = query("SELECT a FROM t WHERE code ILIKE '_a';\nEXECUTE q;");
    assert!(
        matches!(&answer, Outcome::Found { rows, open, .. } if rows.len()==1 && !open.is_empty()),
        "{answer:?}"
    );
}

#[test]
fn distinct_on_is_a_projection_prefix_but_a_function_is_not() {
    let answer = query("SELECT DISTINCT ON (id) * FROM t;");
    assert!(matches!(answer, Outcome::Found { .. }), "{answer:?}");
    let other = query("SELECT sum(x) * 2 FROM t;");
    assert!(matches!(other, Outcome::Clear { .. }), "{other:?}");
}
