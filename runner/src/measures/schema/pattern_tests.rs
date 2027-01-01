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

#[test]
fn privilege_stars_do_not_select_result_columns() {
    for sql in [
        "GRANT SELECT ON inventory.* TO analyst;",
        "REVOKE SELECT, UPDATE ON inventory.* FROM analyst;",
    ] {
        let result = query(sql);
        assert!(matches!(result, Outcome::Clear { .. }), "{result:?}");
    }
}

#[test]
fn an_unread_statement_keeps_the_count_explicitly_partial() {
    for sql in [
        "SELECT * FROM items; SELECT * FROM items WHERE ${condition};",
        "SELECT * FROM items; EXECUTE other;",
    ] {
        let result = query(sql);
        let Outcome::Found { rows, open, .. } = result else {
            panic!("{result:?}");
        };
        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].0.text.as_str(),
            "1 occurrence of wildcard projection in the statements checked. The count is incomplete."
        );
    }
}

#[test]
fn an_unknown_like_operand_only_limits_the_leading_pattern_count() {
    let result = query(
        "SELECT * FROM items WHERE title LIKE $1 ORDER BY random();
         SELECT id FROM items WHERE title LIKE '%box';",
    );
    let Outcome::Found { rows, open, .. } = result else {
        panic!("{result:?}");
    };
    assert_eq!(open.len(), 1);
    assert_eq!(rows.len(), 3);
    for (hit, _) in rows {
        assert_eq!(
            hit.text.contains("incomplete"),
            hit.place.name.as_deref() == Some("leading wildcard"),
            "{hit:?}"
        );
    }
}
