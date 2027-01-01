//! What the reader of SQL gives. The tables and columns are those of the parser of `PostgreSQL`.

use std::path::Path;
use std::sync::Arc;

use super::super::{FormatFile, Formats, SqlKind};
use crate::engine::Work;
use crate::engine::answer::Reason;
use crate::engine::facts::FactSet;

pub(super) fn formats(text: &str) -> Formats {
    let path: Arc<Path> = Arc::from(Path::new("db/1.sql"));
    let mut formats = Formats::default();
    let work = Work::new(1_000_000, None, FactSet::ALL);
    formats.read(&FormatFile { path: &path, text }, &work);
    formats
}

/// Checks the kind, the tables and the columns of one statement.
fn check(text: &str, kind: SqlKind, tables: &str, columns: &str) {
    let formats = formats(text);
    assert_eq!(formats.gaps, [], "{text}");
    assert_eq!(formats.statements.len(), 1, "{text}");
    let statement = &formats.statements[0];
    assert_eq!(statement.kind, kind, "{text}");
    assert_eq!(statement.tables.join(" "), tables, "{text}");
    assert_eq!(statement.columns.join(" "), columns, "{text}");
}

#[test]
fn queries_name_tables_and_columns() {
    use SqlKind::{Delete, Insert, Select, Update};
    for (text, kind, tables, columns) in [
        (
            "SELECT * FROM users WHERE email = ?",
            Select,
            "users",
            "email",
        ),
        (
            "SELECT o.id AS n, count(*) total FROM public.\"Orders\" o LEFT JOIN items i \
             ON i.order_id = o.id, tags t WHERE left(o.name, 2) LIKE '%x' ORDER BY total DESC NULLS LAST",
            Select,
            "public.orders items tags",
            "id order_id name total",
        ),
        (
            "SELECT DISTINCT ON (a) b::numeric(10, 2), extract(year FROM c), date '2026-01-01', \
             sum(d) OVER (PARTITION BY e ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) FROM t",
            Select,
            "t",
            "a b c d e",
        ),
        (
            "SELECT a FROM t WHERE b IS NOT DISTINCT FROM c AND d AT TIME ZONE e > now() FOR UPDATE OF t",
            Select,
            "t",
            "a b c d e",
        ),
        (
            "WITH x (n) AS (SELECT a FROM x), y AS (SELECT n FROM x) SELECT n FROM y, generate_series(1, 2) g (k)",
            Select,
            "x",
            "a n",
        ),
        (
            "WITH gone AS (DELETE FROM a RETURNING id) INSERT INTO b (id) SELECT id FROM gone",
            Insert,
            "a b",
            "id",
        ),
        (
            "INSERT INTO t (a, b) VALUES ($1, :b) ON CONFLICT (a) DO UPDATE SET b = excluded.b",
            Insert,
            "t",
            "a b",
        ),
        (
            "UPDATE ONLY t AS u SET (a, b) = (1, f(x => c)) FROM v WHERE u.id = v.id",
            Update,
            "t v",
            "a b c id",
        ),
        (
            "DELETE FROM a USING b WHERE a.x = b.y",
            Delete,
            "a b",
            "x y",
        ),
        ("(SELECT a FROM t)", Select, "t", "a"),
        (
            "SELECT a FROM t WHERE a % 2 = %s AND b = %(name)s",
            Select,
            "t",
            "a b",
        ),
    ] {
        check(text, kind, tables, columns);
    }
}

#[test]
fn definitions_name_tables_and_columns() {
    use SqlKind::{Alter, Create, Drop, Other};
    for (text, kind, tables, columns) in [
        (
            "CREATE TABLE IF NOT EXISTS t (id bigint PRIMARY KEY, qty int CHECK (qty > 0) DEFAULT 1, \
             u int REFERENCES users (uid), UNIQUE (id, qty), LIKE old INCLUDING ALL) WITH (fillfactor = 70)",
            Create,
            "t users old",
            "id qty u uid",
        ),
        ("CREATE TABLE a AS SELECT b FROM c", Create, "a c", "b"),
        (
            "CREATE UNIQUE INDEX CONCURRENTLY i ON t USING btree (a DESC, lower(b)) INCLUDE (c) WHERE d IS NULL",
            Create,
            "t",
            "a b c d",
        ),
        (
            "CREATE OR REPLACE VIEW v (n) AS SELECT a FROM t",
            Create,
            "v t",
            "n a",
        ),
        (
            "ALTER TABLE t ADD COLUMN a varchar(50) NOT NULL, DROP COLUMN IF EXISTS b, \
             ALTER c TYPE int USING d::int, ADD CONSTRAINT k FOREIGN KEY (e) REFERENCES u (f)",
            Alter,
            "t u",
            "a b c d e f",
        ),
        ("ALTER TABLE t RENAME a TO b", Alter, "t", "a b"),
        ("ALTER TABLE t RENAME TO u", Alter, "t u", ""),
        ("DROP TABLE IF EXISTS a, s.b CASCADE", Drop, "a s.b", ""),
        ("DROP INDEX i", Drop, "", ""),
        ("TRUNCATE a, ONLY b", Other, "", ""),
        ("SET lock_timeout = '2s'", Other, "", ""),
        (
            "CREATE FUNCTION f() RETURNS int AS $x$ SELECT ';' $x$ LANGUAGE sql",
            Other,
            "",
            "",
        ),
    ] {
        check(text, kind, tables, columns);
    }
}

#[test]
fn statements_have_lines_and_a_clean_text() {
    let text = "\
-- one
SELECT  a, /* b /* c */ */ 'x  y'
  FROM t;

COPY t (a) FROM stdin;
1;'
\\.
CREATE TRIGGER x AFTER INSERT ON t BEGIN UPDATE u SET a = 1; END;
COMMIT";
    let formats = formats(text);
    assert_eq!(formats.gaps, []);
    let rows = formats.statements.iter();
    let rows: Vec<(u32, u32, &str)> = rows
        .map(|one| (one.lines.first, one.lines.last, one.text.as_str()))
        .collect();
    let expected = [
        (2, 3, "SELECT a, 'x  y' FROM t"),
        (5, 5, "COPY t (a) FROM stdin"),
        (
            8,
            8,
            "CREATE TRIGGER x AFTER INSERT ON t BEGIN UPDATE u SET a = 1; END",
        ),
        (9, 9, "COMMIT"),
    ];
    assert_eq!(rows, expected);
}

/// `begin` is a name like others: <https://www.postgresql.org/docs/current/sql-keywords-appendix.html>.
#[test]
fn only_a_body_holds_statements() {
    let table = "CREATE TABLE booking (id bigint, begin timestamptz);\nDROP TABLE users;\nCREATE INDEX begin ON a (b);\nCREATE VIEW v AS SELECT begin FROM a;\nDROP TABLE c";
    let read = formats(table);
    assert_eq!((read.statements.len(), read.gaps), (5, vec![]));
    let body = "CREATE OR REPLACE FUNCTION f(begin int) RETURNS int BEGIN ATOMIC SELECT 1; SELECT CASE WHEN a THEN 1 END FROM t; END;\nDROP TABLE c";
    let with_body = formats(body);
    assert_eq!((with_body.statements.len(), with_body.gaps), (2, vec![]));
    // Nobody knows where this body ends.
    let open = formats("SELECT 1;\nCREATE PROCEDURE p() BEGIN\nDELETE FROM a;\nDROP TABLE c;");
    assert_eq!(open.statements.len(), 1);
    let lines = open.gaps[0].lines.unwrap();
    assert_eq!((lines.first, lines.last), (2, 4));
}

#[test]
fn a_statement_that_is_not_understood_is_a_gap_and_the_next_one_counts() {
    for text in [
        "DO $$ BEGIN DROP TABLE t; END $$",
        "MERGE INTO a USING b ON true WHEN MATCHED THEN DELETE",
        "SELECT a FROM {{ table }}",
        "ALTER TABLE t MODIFY a int",
        "CREATE TABLE `t` (a int, KEY k (a))",
        "SELECT (a FROM t",
        "SELECT a FROM [t]",
        "\\connect other",
    ] {
        let formats = formats(&format!("SELECT 1;\n{text}\n;\nSELECT 2"));
        let is_open = text.starts_with("SELECT (");
        let expected = if is_open { 1 } else { 2 };
        assert_eq!(formats.statements.len(), expected, "{text}");
        let lines = formats.gaps[0].lines.unwrap();
        assert_eq!((lines.first, formats.gaps.len()), (2, 1), "{text}");
        assert_eq!(formats.gaps[0].reason, Reason::UnknownForm, "{text}");
    }
}

#[test]
fn a_file_that_cannot_be_split_gives_nothing() {
    for text in [
        "SELECT 1; SELECT 'a",
        "SELECT 1; /* a",
        "SELECT 1;\nDELIMITER //\nSELECT 2//",
    ] {
        let formats = formats(text);
        assert_eq!(formats.statements, [], "{text}");
        assert_eq!(formats.gaps[0].lines, None, "{text}");
    }
}

#[test]
fn literal_membership_sets_are_separate_and_computed_lists_are_open() {
    let sql =
        "SELECT * FROM job WHERE phase IN ('queued', 'can''t run') AND region in ('east','west')";
    assert_eq!(
        super::membership(sql).unwrap(),
        vec![vec!["queued", "can't run"], vec!["east", "west"]]
    );
    assert_eq!(
        super::membership("CHECK (phase IN ('queued',$1))"),
        Err(crate::engine::answer::Reason::UnknownForm)
    );
}
