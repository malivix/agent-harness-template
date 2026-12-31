//! A lock is relevant to readers or writers of an existing relation only.

use super::tests::{CONFIG, TABLE};
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "blocking-migration";

fn change(sql: &str) -> Outcome {
    judged(
        ROW,
        &[CONFIG, TABLE, ("db/2.sql", sql)],
        Some(&[CONFIG, TABLE]),
    )
    .outcome
}

#[test]
fn locks_on_an_old_table_explain_the_wait_and_rewrite() {
    for (sql, mode, detail) in [
        ("CREATE INDEX ix ON items(b);", "SHARE", "writers"),
        ("CREATE UNIQUE INDEX ON items(b);", "SHARE", "writers"),
        (
            "ALTER TABLE items DROP COLUMN b;",
            "ACCESS EXCLUSIVE",
            "no rewrite",
        ),
        (
            "ALTER TABLE items ADD COLUMN x INTEGER DEFAULT 1;",
            "ACCESS EXCLUSIVE",
            "no rewrite",
        ),
        (
            "ALTER TABLE items ADD COLUMN x FLOAT DEFAULT random();",
            "ACCESS EXCLUSIVE",
            "rewrite required",
        ),
        (
            "ALTER TABLE items ALTER COLUMN b SET NOT NULL;",
            "ACCESS EXCLUSIVE",
            "scan",
        ),
    ] {
        let answer = change(sql);
        let Outcome::Found { rows, open, .. } = answer else {
            panic!("{sql}: {answer:?}")
        };
        assert!(open.is_empty(), "{open:?}");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, Newness::New);
        let hit = &rows[0].0;
        assert!(
            hit.text.contains(mode) && hit.text.contains(detail),
            "{hit:?}"
        );
        assert_eq!(hit.place.lines.unwrap().first, 1);
    }
}

#[test]
fn concurrent_new_or_bounded_metadata_changes_are_clear() {
    for sql in [
        "CREATE INDEX CONCURRENTLY ix ON items(b);",
        "CREATE TABLE parts(x INTEGER); CREATE INDEX ix ON parts(x);",
        "BEGIN; SET LOCAL lock_timeout='1s'; ALTER TABLE items ADD COLUMN x TEXT; COMMIT;",
        "SET lock_timeout = '500ms'; ALTER TABLE items ADD COLUMN x INTEGER DEFAULT 1;",
    ] {
        let answer = change(sql);
        assert!(matches!(answer, Outcome::Clear { .. }), "{sql}: {answer:?}");
    }
}

#[test]
fn a_lock_timeout_does_not_limit_the_scan_or_survive_a_local_commit() {
    for sql in [
        "BEGIN; SET LOCAL lock_timeout='1s'; COMMIT;\nALTER TABLE items ADD COLUMN extra TEXT;",
        "SET lock_timeout='2s';\nCREATE INDEX ix ON items(b);",
        "SET lock_timeout=0;\nALTER TABLE items ADD COLUMN extra TEXT;",
    ] {
        let answer = change(sql);
        assert!(
            matches!(&answer,Outcome::Found {rows,..} if rows.len()==1 && rows[0].0.place.lines.unwrap().first==2),
            "{sql}: {answer:?}"
        );
    }
}

#[test]
fn a_migration_needs_a_known_version_and_a_readable_operation() {
    let unspecified = CONFIG.1.replace("version=16\n", "");
    let config = (CONFIG.0, unspecified.as_str());
    for answer in [
        change("ALTER TABLE items ADD COLUMN x TEXT DEFAULT custom_value();"),
        change("DO $$ BEGIN END $$;"),
        judged(
            ROW,
            &[config, TABLE, ("db/2.sql", "CREATE INDEX ix ON items(b);")],
            Some(&[config, TABLE]),
        )
        .outcome,
    ] {
        assert!(
            matches!(&answer,Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)),
            "{answer:?}"
        );
    }
}

#[test]
fn only_a_completed_lint_at_the_same_site_corroborates_an_index() {
    use crate::adapters::{Evidence, EvidenceFact, Request};
    use crate::measures::Catalog;
    use crate::parsers::facts::{Beside, Case};
    use std::collections::BTreeMap;
    let current = ("db/2.sql", "CREATE INDEX ix ON items(b);");
    let files = |values: &[(&str, &str)]| {
        values
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect::<BTreeMap<_, _>>()
    };
    let case = Case {
        files: files(&[CONFIG, TABLE, current]),
        base: Some(files(&[CONFIG, TABLE])),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    let lint = "type-and-lint-findings";
    let rule = "require-concurrent-index-creation";
    for (done, path, line, expected) in [
        (true, current.0, 1, Some(rule)),
        (false, current.0, 1, None),
        (true, current.0, 2, None),
        (true, TABLE.0, 1, None),
    ] {
        let request = Request {
            adapter: "tool_reports".into(),
            ..Request::default()
        };
        let mut report = Evidence::begin(&request, "linter", "1");
        let item = "report:lint.sarif";
        if done {
            report.done.insert(lint.into(), vec![item.into()]);
        }
        report.facts.push(EvidenceFact {
            row: lint.into(),
            item: item.into(),
            path: Some(path.into()),
            line: Some(line),
            name: Some(rule.into()),
            value: 1.0,
            unit: None,
            base: None,
            text: None,
            tries: None,
        });
        let side = Beside {
            evidence: Some(&report),
            ..Beside::NOTHING
        };
        let answer = case.judge(row, &super::UNIT, side).unwrap().outcome;
        let Outcome::Found { rows, .. } = answer else {
            panic!("{answer:?}")
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.also_reported_by, expected);
    }
}

#[test]
fn old_column_types_and_constraint_validation_determine_lock_cost() {
    for (sql, cost) in [
        (
            "SET lock_timeout=1000; ALTER TABLE items ALTER COLUMN b TYPE bigint;",
            "rewrite required",
        ),
        (
            "SET lock_timeout=1000; ALTER TABLE items ADD CONSTRAINT enough CHECK (a > 5);",
            "scan",
        ),
        ("ALTER TABLE ONLY public.items DROP COLUMN b;", "no rewrite"),
        ("ALTER TABLE items ALTER a SET DEFAULT 7;", "no rewrite"),
        ("ALTER TABLE items ADD COLUMN x INTEGER NOT NULL;", "scan"),
    ] {
        let answer = change(sql);
        assert!(
            matches!(&answer,Outcome::Found {rows,..} if rows.len()==1 && rows[0].0.text.contains(cost)),
            "{sql}: {answer:?}"
        );
    }
}

#[test]
fn bounded_changes_delayed_validation_and_read_queries_are_clear() {
    for sql in [
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS idx ON public.items(a);",
        "CREATE TABLE boxes (size int); ALTER TABLE boxes ALTER COLUMN size TYPE bigint;",
        "SET lock_timeout=1; ALTER TABLE items ADD CHECK (a > 0) NOT VALID;",
        "SET lock_timeout=1; ALTER TABLE items ALTER COLUMN a SET DEFAULT random();",
        "SET lock_timeout=1; ALTER TABLE items ALTER COLUMN a TYPE int4;",
        "-- ALTER TABLE items DROP COLUMN a;\nSELECT count(*) FROM items;",
        "/* CREATE INDEX ix ON items(a); */ SELECT a FROM items;",
        "SELECT 'ALTER TABLE items ADD COLUMN x INTEGER;' AS note;",
    ] {
        let answer = change(sql);
        assert!(matches!(answer, Outcome::Clear { .. }), "{sql}: {answer:?}");
    }
}

#[test]
fn incomplete_predicates_and_unresolved_expressions_stay_open() {
    for sql in [
        "CREATE INDEX ix ON items(a) WHERE;",
        "ALTER TABLE items ADD CHECK ();",
        "SELECT custom_ddl();",
        "ALTER TABLE items ALTER a TYPE custom;",
        "ALTER TABLE items ADD x int, DROP COLUMN a;",
    ] {
        let answer = change(sql);
        assert!(
            matches!(answer, Outcome::Unknown { .. }),
            "{sql}: {answer:?}"
        );
    }
}

#[test]
fn edits_to_the_last_migration_do_not_reuse_its_settings() {
    let old = (
        "db/1.sql",
        "CREATE TABLE items(a INT); SET lock_timeout='1s';",
    );
    let edited = format!("{} ALTER TABLE items ADD COLUMN x TEXT;", old.1);
    let answer = judged(ROW, &[CONFIG, (old.0, &edited)], Some(&[CONFIG, old])).outcome;
    assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
}

#[test]
fn repeated_null_checks_with_a_timeout_need_no_second_scan() {
    let old = (
        "db/1.sql",
        "CREATE TABLE items(a INT NOT NULL, b INT PRIMARY KEY);",
    );
    for name in ["a", "b"] {
        let sql =
            format!("SET lock_timeout=500; ALTER TABLE items ALTER COLUMN {name} SET NOT NULL;");
        let answer = judged(
            ROW,
            &[CONFIG, old, ("db/2.sql", &sql)],
            Some(&[CONFIG, old]),
        )
        .outcome;
        assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
    }
}

#[test]
fn serial_aliases_still_require_a_rewrite_with_a_timeout() {
    for kind in ["serial2", "serial4", "serial8"] {
        let answer = change(&format!(
            "SET lock_timeout=500; ALTER TABLE items ADD COLUMN n {kind};"
        ));
        assert!(
            matches!(&answer,Outcome::Found { rows,.. } if rows[0].0.text.contains("rewrite required")),
            "{answer:?}"
        );
    }
}

#[test]
fn a_domain_can_supply_its_own_constraints_or_default() {
    let answer = change("SET lock_timeout=500; ALTER TABLE items ADD COLUMN n custom_type;");
    assert!(matches!(answer, Outcome::Unknown { .. }), "{answer:?}");
}

#[test]
fn a_table_primary_key_requires_all_its_columns() {
    let old = (
        "db/1.sql",
        "CREATE TABLE items(a INT, b INT, CONSTRAINT pair PRIMARY KEY (a,b));",
    );
    let sql = "SET lock_timeout=500; ALTER TABLE items ALTER COLUMN b SET NOT NULL;";
    let answer = judged(ROW, &[CONFIG, old, ("db/2.sql", sql)], Some(&[CONFIG, old])).outcome;
    assert!(matches!(answer, Outcome::Clear { .. }), "{answer:?}");
}

#[test]
fn lock_modes_show_how_many_modes_they_conflict_with() {
    for (sql, conflicts) in [
        ("CREATE INDEX ix ON items(b);", "5 of 8"),
        ("ALTER TABLE items ALTER COLUMN a SET NOT NULL;", "8 of 8"),
    ] {
        let answer = change(sql);
        assert!(
            matches!(&answer,Outcome::Found { rows,.. } if rows[0].0.text.contains(conflicts)),
            "{answer:?}"
        );
    }
}
