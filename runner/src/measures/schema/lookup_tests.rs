//! Leading key checks for simple predicates, joins and references.

use super::tests::CONFIG;
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "filter-without-index";
const DDL: &str = "CREATE TABLE items(id INT PRIMARY KEY, code TEXT, amount INT);";
const LOOKUP: &str = "SELECT id FROM items WHERE code = ?;";

#[test]
fn without_a_database_a_missing_name_is_partial_and_a_match_cannot_clear_the_query() {
    let check = |sql: &str| {
        let initial = [CONFIG, ("db/1.sql", DDL)];
        judged(
            "queries-off-schema",
            &[initial[0], initial[1], ("query.sql", sql)],
            Some(&initial),
        )
        .outcome
    };
    for sql in ["SELECT emial FROM items;", "SELECT id FROM parcels;"] {
        let result = check(sql);
        assert!(
            matches!(&result,Outcome::Found { rows,open,.. } if !open.is_empty() && rows.len()==1),
            "{result:?}"
        );
    }
    for sql in [
        "SELECT id FROM items;",
        "SELECT id AS other FROM items;",
        "CREATE TEMP TABLE hidden(item INT); SELECT item FROM hidden;",
    ] {
        let result = check(sql);
        assert!(matches!(result, Outcome::Unknown { .. }), "{result:?}");
    }
}

fn query(ddl: &str, text: &str) -> Outcome {
    let source = ("db/1.sql", ddl);
    judged(
        ROW,
        &[CONFIG, source, ("src/find.sql", text)],
        Some(&[CONFIG, source]),
    )
    .outcome
}

#[test]
fn the_first_column_and_operator_determine_possible_support() {
    for (index, query_text, missing) in [
        ("", LOOKUP, true),
        ("CREATE INDEX ix ON items(amount,code);", LOOKUP, true),
        ("CREATE INDEX ix ON items(code,amount);", LOOKUP, false),
        ("CREATE INDEX ix ON items USING hash(code);", LOOKUP, false),
        (
            "CREATE INDEX ix ON items USING hash(code);",
            "SELECT id FROM items WHERE code > 'a';",
            true,
        ),
        ("", "SELECT code FROM items WHERE id = $1;", false),
        (
            "CREATE INDEX ix ON items(code,amount);",
            "SELECT id FROM items WHERE code = $1 AND amount >= 1;",
            false,
        ),
    ] {
        let answer = query(&format!("{DDL}\n{index}"), query_text);
        if missing {
            assert!(
                matches!(&answer,Outcome::Found { rows,open,.. } if open.is_empty() && matches!(rows.as_slice(), [(_,Newness::New)])),
                "{index}: {answer:?}"
            );
        } else {
            assert!(
                matches!(&answer, Outcome::Clear { .. }),
                "{index}: {answer:?}"
            );
        }
    }
}

#[test]
fn a_join_checks_both_aliased_sides_and_honors_the_primary_key() {
    let sql = format!("{DDL}\nCREATE TABLE tags(item INT);");
    let text = "SELECT i.code FROM items AS i JOIN tags t ON t.item = i.id;";
    let answer = query(&sql, text);
    assert!(
        matches!(&answer,Outcome::Found{rows,..} if rows.len()==1 && rows[0].0.text.contains("tags.item")),
        "{answer:?}"
    );
    let indexed = query(&format!("{sql}\nCREATE INDEX ix ON tags(item);"), text);
    assert!(matches!(indexed, Outcome::Clear { .. }), "{indexed:?}");
}

#[test]
fn unrelated_predicates_and_computed_operands_stay_open() {
    let ddl = format!("{DDL}\nCREATE INDEX ix ON items(code) WHERE amount > 0;");
    for (sql, text) in [
        (ddl.as_str(), LOOKUP),
        (DDL, "SELECT id FROM items WHERE lower(code) = ?;"),
        (DDL, "SELECT id FROM items WHERE missing = ?;"),
    ] {
        let answer = query(sql, text);
        assert!(
            matches!(&answer, Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)),
            "{answer:?}"
        );
    }
}

#[test]
fn only_a_previously_declared_small_table_is_exempt() {
    let prior = format!(
        "{}\n[[small_table]]\ndatabase='app'\ntable='items'\n",
        CONFIG.1
    );
    let config = (CONFIG.0, prior.as_str());
    for (before, covered) in [(CONFIG, false), (config, true)] {
        let now = [config, ("db/1.sql", DDL), ("src/find.sql", LOOKUP)];
        let answer = judged(ROW, &now, Some(&[before, ("db/1.sql", DDL)])).outcome;
        if covered {
            assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
        } else {
            assert!(matches!(answer, Outcome::Found { .. }), "{answer:?}");
        }
    }
}

#[test]
fn a_reference_uses_the_child_key() {
    let sql = format!("{DDL}\nCREATE TABLE tags(item INT REFERENCES items(id));");
    let head = [CONFIG, ("db/1.sql", sql.as_str())];
    let base = [CONFIG, ("db/1.sql", DDL)];
    let answer = judged(ROW, &head, Some(&base)).outcome;
    assert!(
        matches!(&answer,Outcome::Found{rows,..} if rows.len()==1 && rows[0].0.text.contains("tags.item") && rows[0].1==Newness::New),
        "{answer:?}"
    );
    let change = ("db/2.sql", "CREATE INDEX child ON tags(item);");
    let indexed = judged(ROW, &[head[0], head[1], change], Some(&base)).outcome;
    assert!(matches!(indexed, Outcome::Clear { .. }), "{indexed:?}");
}

#[test]
fn renames_preserve_the_old_reference() {
    let source = (
        "db/1.sql",
        "CREATE TABLE p(id INT PRIMARY KEY); CREATE TABLE c(pid INT REFERENCES p(id));",
    );
    for sql in [
        "ALTER TABLE c RENAME COLUMN pid TO owner;",
        "ALTER TABLE c RENAME TO child;",
        "ALTER TABLE p RENAME TO parent;",
        "ALTER TABLE p RENAME COLUMN id TO code;",
    ] {
        let answer = judged(
            ROW,
            &[CONFIG, source, ("db/2.sql", sql)],
            Some(&[CONFIG, source]),
        )
        .outcome;
        assert!(
            matches!(&answer,Outcome::Found { rows, .. } if matches!(rows.as_slice(), [(_,Newness::Old)])),
            "{sql}: {answer:?}"
        );
    }
}

#[test]
fn a_second_query_does_not_consume_the_same_history() {
    let source = ("db/1.sql", DDL);
    let first = ("src/z.sql", LOOKUP);
    let repeat = ("src/a.sql", LOOKUP);
    let answer = judged(
        ROW,
        &[CONFIG, source, first, repeat],
        Some(&[CONFIG, source, first]),
    )
    .outcome;
    let Outcome::Found { rows, .. } = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(rows.len(), 2);
    for (hit, age) in rows {
        let path = hit.place.path.unwrap();
        assert_eq!(
            age,
            if path.as_ref() == std::path::Path::new(repeat.0) {
                Newness::New
            } else {
                Newness::Old
            }
        );
    }
}
