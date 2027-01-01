//! Object identity in ordered SQL migrations.

use super::super::{lexer, names::Steps};
use crate::engine::answer::Reason;

fn parts(text: &str) -> Result<(Option<String>, String), Reason> {
    let tokens = lexer::tokens(text)?;
    let mut at = Steps::new(&tokens);
    let name = super::relation(&mut at)?;
    super::alter::end(&at)?;
    Ok((name.schema, name.name))
}

#[test]
fn quoted_dots_and_doubled_quotes_remain_in_one_identifier() {
    assert_eq!(
        parts(r#"MySchema."Entries.2026""A""#),
        Ok((Some("myschema".to_owned()), "Entries.2026\"A".to_owned()))
    );
    assert_eq!(parts(r#""A.B""#), Ok((None, "A.B".to_owned())));
    assert_ne!(parts(r#""Entries""#), parts("Entries"));
    assert_eq!(parts("eNtRiEs"), parts(r#""entries""#));
}

#[test]
fn ambiguous_names_do_not_become_a_usable_relation() {
    let long = "x".repeat(64);
    for text in ["", "a.", ".x", "db.a.x", "a.'x'", "a.`x`", "\"\"", &long] {
        assert_eq!(parts(text), Err(Reason::UnknownForm), "{text}");
    }
    assert_eq!(parts(&"x".repeat(63)).unwrap().1.len(), 63);
}

fn statement(text: &str) -> super::SqlStatement {
    let facts = super::super::tests::formats(text);
    assert_eq!(facts.gaps, [], "{text}");
    assert_eq!(facts.statements.len(), 1);
    facts.statements.into_iter().next().unwrap()
}

fn apply(state: &mut super::Schema, text: &str) -> Result<(), Reason> {
    let work = crate::engine::Work::new(1_000_000, None, crate::engine::facts::FactSet::ALL);
    state.apply(&statement(text), &work)
}

#[test]
fn the_definition_keeps_the_type_constraints_and_exact_relation() {
    let mut state = super::Schema::default();
    apply(&mut state, "CREATE TABLE app.entries(id INTEGER PRIMARY KEY, ref TEXT NOT NULL, seq INTEGER, flag INTEGER)").unwrap();
    apply(&mut state, r#"CREATE TABLE app."Entries"(ref VARCHAR(50))"#).unwrap();
    let entries = state.table(Some("app"), "entries").unwrap();
    assert_eq!(entries.columns.len(), 4);
    assert_eq!(entries.columns["id"].key, super::Constraint::Primary);
    assert!(entries.columns["ref"].required);
    assert!(!entries.columns["seq"].required);
    assert_eq!(entries.columns["flag"].kind, "INTEGER");
    let other = state.table(Some("app"), "Entries").unwrap();
    assert_eq!(other.columns["ref"].kind, "VARCHAR(50)");
    assert!(state.table(None, "entries").is_none());
}

#[test]
fn a_failed_definition_does_not_leave_half_a_table() {
    let mut state = super::Schema::default();
    assert_eq!(
        apply(&mut state, "CREATE TABLE x(a INTEGER, a TEXT)"),
        Err(Reason::UnknownForm)
    );
    assert!(state.table(None, "x").is_none());
}

#[test]
fn index_columns_retain_their_order_and_constraints() {
    let mut state = super::Schema::default();
    apply(
        &mut state,
        "CREATE TABLE events(seq INTEGER, key TEXT NOT NULL, flag INTEGER)",
    )
    .unwrap();
    apply(&mut state, "CREATE INDEX ix ON events(key ASC, seq DESC)").unwrap();
    apply(
        &mut state,
        "CREATE UNIQUE INDEX alive ON events(key) WHERE flag = 1",
    )
    .unwrap();
    let indexes = &state.table(None, "events").unwrap().indexes;
    assert_eq!(indexes.len(), 2);
    let pair = &indexes["ix"];
    assert_eq!(pair.keys[0].name, "key");
    assert!(!pair.keys[0].descending);
    assert_eq!(pair.keys[1].name, "seq");
    assert!(pair.keys[1].descending);
    assert!(!pair.unique);
    assert!(pair.scope.predicate.is_none());
    assert!(indexes["alive"].unique);
    assert_eq!(
        indexes["alive"].scope.predicate.as_deref(),
        Some("flag = 1")
    );
}

#[test]
fn expression_index_does_not_turn_into_a_column_index() {
    let mut state = super::Schema::default();
    apply(&mut state, "CREATE TABLE events(label TEXT)").unwrap();
    let result = apply(&mut state, "CREATE INDEX expr ON events(lower(label))");
    assert_eq!(result, Err(Reason::UnknownForm));
    assert!(state.table(None, "events").unwrap().indexes.is_empty());
}

#[test]
fn renames_and_removals_update_only_the_matching_schema() {
    let mut state = super::Schema::default();
    for schema in ["a", "b"] {
        apply(
            &mut state,
            &format!("CREATE TABLE {schema}.items (k INTEGER)"),
        )
        .unwrap();
        apply(
            &mut state,
            &format!("CREATE INDEX ix ON {schema}.items (k DESC)"),
        )
        .unwrap();
    }
    for step in [
        "ALTER TABLE a.items RENAME COLUMN k TO code",
        "ALTER TABLE a.items RENAME TO entries",
        "ALTER TABLE a.entries ADD COLUMN label VARCHAR(50)",
    ] {
        apply(&mut state, step).unwrap();
    }
    let table = state.table(Some("a"), "entries").unwrap();
    assert_eq!(table.indexes["ix"].keys[0].name, "code");
    assert_eq!(table.columns["label"].kind, "VARCHAR(50)");
    assert!(state.table(Some("a"), "items").is_none());
    apply(&mut state, "ALTER TABLE a.entries DROP COLUMN label").unwrap();
    apply(&mut state, "DROP INDEX a.ix").unwrap();
    let remaining = state.table(Some("a"), "entries").unwrap();
    assert!(remaining.indexes.is_empty());
    assert!(!remaining.columns.contains_key("label"));
    apply(&mut state, "DROP TABLE a.entries").unwrap();
    assert!(state.table(Some("a"), "entries").is_none());
    assert_eq!(
        state.table(Some("b"), "items").unwrap().indexes["ix"].keys[0].name,
        "k"
    );
}

#[test]
fn failed_changes_do_not_replace_existing_items() {
    let mut state = super::Schema::default();
    apply(&mut state, "CREATE TABLE a(x TEXT, y INTEGER)").unwrap();
    apply(&mut state, "CREATE TABLE b(z TEXT)").unwrap();
    apply(&mut state, "CREATE INDEX ix ON a(x)").unwrap();
    for change in [
        "ALTER TABLE a RENAME TO b",
        "ALTER TABLE a RENAME COLUMN x TO y",
        "ALTER TABLE a ADD COLUMN x INTEGER",
        "CREATE INDEX ix ON b(z)",
        "CREATE INDEX broken ON a(x) WHERE",
        "DROP TABLE a, b",
    ] {
        assert_eq!(
            apply(&mut state, change),
            Err(Reason::UnknownForm),
            "{change}"
        );
    }
    assert_eq!(state.table(None, "a").unwrap().columns["x"].kind, "TEXT");
    assert!(state.table(None, "b").unwrap().indexes.is_empty());
}

/// The fixture contains the independent SQLite catalogue after each
/// statement, restricted to syntax shared with PostgreSQL.
#[test]
fn the_catalogue_matches_the_database_after_each_step() {
    use serde_json::{Value, json};
    let mut state = super::Schema::default();
    let cases = include_str!("migrations.jsonl");
    assert_eq!(cases.lines().count(), 13);
    for line in cases.lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        let step = row["step"].as_str().unwrap();
        apply(&mut state, step).unwrap();
        let mut actual = json!({});
        for (relation, table) in &state.tables {
            assert_eq!(relation.schema, None);
            let mut columns = json!({});
            for (name, column) in &table.columns {
                columns[name] = json!({
                    "kind": column.kind, "required": column.required,
                    "primary": u8::from(column.key == super::Constraint::Primary)
                });
            }
            let mut indexes = json!({});
            for (name, index) in &table.indexes {
                let keys: Vec<_> = index.keys.iter().map(key_order).collect();
                indexes[name] = json!({
                    "keys": keys, "condition": index.scope.predicate, "unique": index.unique
                });
            }
            actual[&relation.name] = json!({"columns": columns, "indexes": indexes});
        }
        assert_eq!(actual, row["state"], "{step}");
    }
}

fn key_order(key: &super::index::Key) -> [&str; 2] {
    [&key.name, if key.descending { "desc" } else { "asc" }]
}

fn replay_work(count: usize, steps: u64) -> (Result<u64, Reason>, u64) {
    use crate::engine::{Work, facts::FactSet};
    use std::fmt::Write as _;
    let mut sql = String::new();
    for i in 0..count {
        writeln!(sql, "CREATE TABLE batch{i}(x INTEGER);").unwrap();
        writeln!(sql, "CREATE INDEX item{i} ON batch{i}(x);").unwrap();
        writeln!(sql, "ALTER TABLE batch{i} RENAME COLUMN x TO y;").unwrap();
    }
    let facts = super::super::tests::formats(&sql);
    assert_eq!(facts.gaps, []);
    let work = Work::new(steps, None, FactSet::ALL);
    let list: Vec<_> = facts.statements.iter().collect();
    let value = super::overlaps(&list, &work).map(|a| a.0);
    (value, work.spent())
}

#[test]
fn separate_tables_pay_for_their_own_keys_and_stop_at_the_limit() {
    let (a, first) = replay_work(100, 10_000_000);
    let (b, second) = replay_work(200, 10_000_000);
    assert_eq!(a, Ok(100));
    assert_eq!(b, Ok(200));
    assert_eq!(replay_work(100, 20).0, Err(Reason::WorkLimit));
    assert!(second * 10 <= first * 22, "{first} to {second}");
}
